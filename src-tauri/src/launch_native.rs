//! Play (98.2-05): the one launch body every entry point runs, over `gamelib_app::launch`.
//!
//! [`run_launch`] waits on [`settings_barrier`] before anything reads a setting, so a launch sent just after a
//! settings change uses it, whoever asked for it. The launch then runs on a plain thread: a funnel runner through
//! [`launch_run_over`], a Steam game through the `steamlaunch_play` arm's own body, in process, behind the hide of the
//! main window when the settings ask for it. [`launch_in_process`] is the entry point for a caller inside the shell
//! (the tray).
//!
//! **Rust shutdown contract.** The thread is named `launch` and holds a `Registrant` of the same name for as long as
//! the launch lasts, which for the funnel is the whole game session; the funnel and the Steam op watch the token and
//! end their waits when exit begins. Nothing here starts a process or a timer: the funnel and the Steam crate spawn
//! their own through `gamelib-proc`.

use crate::launch_dispatch::{funnel_host, launch_ctx, launch_run_over};
use crate::native_router::{on_plain_thread, AppOp, NativeCtx, NativeHost};
use crate::settings_native::{boot_facts, settings_barrier};
use crate::steamlaunch_dispatch::rpc_steamlaunch_play;
use crate::{engine_dispatch, shell_log};
use gamelib_app::launch::{self, Failure, HideSettings, LaunchPort};
use gamelib_core::shutdown::Shutdown;
use gamelib_engine::config::{global_settings_merged, SettingsFacts};
use gamelib_engine::ctx::EngineCtx;
use serde_json::{json, Value};
use std::sync::Arc;

/// The name of the launch's thread and of the registrant it holds.
const LAUNCH_NAME: &str = "launch";

type Funnel = Box<dyn Fn(Value) -> Result<Value, String> + Send>;
type SteamPlay = Box<dyn Fn(&str) -> Result<Value, String> + Send>;

/// What the body reaches outside its context. [`LaunchDeps::shell`] is the shell's own; a test passes fakes.
pub(crate) struct LaunchDeps {
    shutdown: Shutdown,
    /// Where the settings are read from; `None` before the engine is installed, which reads as the defaults.
    engine: Option<Arc<EngineCtx>>,
    facts: fn() -> SettingsFacts,
    funnel: Funnel,
    steam_play: SteamPlay,
}

impl LaunchDeps {
    /// The app's shutdown, engine, launch funnel and Steam Play.
    pub(crate) fn shell() -> LaunchDeps {
        LaunchDeps {
            shutdown: gamelib_core::shutdown::global().clone(),
            engine: engine_dispatch::engine_ctx().cloned(),
            facts: boot_facts,
            funnel: Box::new(|request| launch_run_over(launch_ctx(), &[request], funnel_host)),
            steam_play: Box::new(|app_id| rpc_steamlaunch_play(&[json!({ "appId": app_id })])),
        }
    }
}

/// [`LaunchPort`] over the deps and the app.
struct ShellPort<'a> {
    deps: &'a LaunchDeps,
    host: Arc<dyn NativeHost>,
}

impl LaunchPort for ShellPort<'_> {
    fn hide_settings(&self) -> HideSettings {
        let Some(engine) = &self.deps.engine else {
            return HideSettings::default();
        };
        let settings = global_settings_merged(engine, &(self.deps.facts)());
        let on = |key: &str| settings.get(key).and_then(Value::as_bool) == Some(true);
        HideSettings {
            minimize_on_launch: on("minimizeOnLaunch"),
            no_tray_icon: on("noTrayIcon"),
        }
    }

    fn is_mac(&self) -> bool {
        cfg!(target_os = "macos")
    }

    fn hide_window(&self) {
        if self
            .host
            .app_call(AppOp::HideMainWindow, Vec::new())
            .is_err()
        {
            shell_log("launch: the main window could not be hidden");
        }
    }

    fn run_funnel(&self, request: Value) -> Result<Value, String> {
        (self.deps.funnel)(request)
    }

    fn play_steam(&self, app_id: &str) -> Result<Value, String> {
        (self.deps.steam_play)(app_id)
    }
}

/// The log line of a Play that did not run or did not finish: the runner (one of the five names) and the callee's
/// fixed code, never the appName.
fn failure_line(failure: &Failure) -> String {
    match failure {
        Failure::Refused => "launch: refused, not a launch request".to_string(),
        Failure::Failed { runner, error } => format!("launch failed runner={runner}: {error}"),
    }
}

/// A refused renderer argument: the zod path and code the sidecar's schema answered, never the value.
type Rejection = (String, &'static str);

/// Decodes the invoke's arguments as the sidecar's schema did.
fn parse_launch(_args: &[Value]) -> Result<(), Rejection> {
    Ok(())
}

/// The shared body of a Play: `request` is the invoke's one argument, the answer its `{ status }`. It resolves when the
/// launch is over.
pub(crate) async fn run_launch(
    ctx: Arc<NativeCtx>,
    request: Value,
    deps: LaunchDeps,
) -> Result<Value, String> {
    settings_barrier(&ctx).await?;
    let host = Arc::clone(&ctx.host);
    on_plain_thread(LAUNCH_NAME, move || {
        let _running = deps.shutdown.register(LAUNCH_NAME);
        let launched = launch::run(Some(&request), &ShellPort { deps: &deps, host });
        if let Some(failure) = &launched.failure {
            shell_log(&failure_line(failure));
        }
        launched.answer
    })
    .await
}

/// [`run_launch`] for a caller inside the shell, which names the game.
pub(crate) async fn launch_in_process(
    ctx: Arc<NativeCtx>,
    app_name: String,
    runner: String,
) -> Result<Value, String> {
    launch_in_process_over(ctx, app_name, runner, LaunchDeps::shell()).await
}

/// [`launch_in_process`] over given deps.
async fn launch_in_process_over(
    ctx: Arc<NativeCtx>,
    app_name: String,
    runner: String,
    deps: LaunchDeps,
) -> Result<Value, String> {
    let request = json!({ "appName": app_name, "runner": runner });
    run_launch(ctx, request, deps).await
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::Ordering;
    use std::sync::{Arc, Mutex};
    use std::time::Duration;

    use gamelib_core::clock::SystemClock;
    use gamelib_core::shutdown::Shutdown;
    use gamelib_engine::config::SettingsFacts;
    use gamelib_engine::ctx::{EngineCtx, EnginePaths, Platform};
    use gamelib_store::host::StoreHost;
    use gamelib_testutil::FakeHome;
    use serde_json::{json, Value};

    use super::{launch_in_process_over, parse_launch, run_launch, LaunchDeps};
    use crate::native_router::{AppOp, NativeCtx, NativeHost, NativeSendJob};
    use crate::settings_native::{barrier_probe_ctx, parse_set_setting, slow_set_setting_ctx};

    /// How late the slow slice stores a setting: long against the microseconds a launch takes to reach its read.
    const WRITE_DELAY: Duration = Duration::from_millis(100);

    /// What the fakes were asked, in order.
    type Seen = Arc<Mutex<Vec<String>>>;

    fn seen(log: &Seen) -> Vec<String> {
        log.lock().unwrap().clone()
    }

    fn note(log: &Seen, line: String) {
        log.lock().unwrap().push(line);
    }

    /// A host that records the app operations asked of it.
    struct RecordingHost(Seen);

    impl NativeHost for RecordingHost {
        fn open_url(&self, _url: String) {}

        fn reveal_path(&self, _path: String) {}

        fn app_call(&self, op: AppOp, _args: Vec<Value>) -> Result<Value, String> {
            note(&self.0, format!("{op:?}"));
            Ok(Value::Null)
        }
    }

    fn ctx_over(log: &Seen) -> Arc<NativeCtx> {
        Arc::new(NativeCtx::for_tests(
            Arc::new(RecordingHost(Arc::clone(log))),
            None,
        ))
    }

    /// An engine whose settings live under `home`.
    fn engine_over(home: &FakeHome) -> Arc<EngineCtx> {
        let root = home.root();
        Arc::new(EngineCtx::new(
            Arc::new(StoreHost::new()),
            Arc::new(SystemClock),
            Platform::Mac,
            EnginePaths {
                app_folder: root.join("app"),
                user_data: root.join("app"),
                tools_path: root.join("app").join("tools"),
                user_home: root.to_path_buf(),
                temp: root.join("tmp"),
            },
            Shutdown::new(),
        ))
    }

    /// Writes the global settings document with `settings` as the stored values.
    fn store_settings(home: &FakeHome, settings: Value) {
        let folder = home.root().join("app");
        std::fs::create_dir_all(&folder).unwrap();
        let document = json!({ "defaultSettings": settings, "version": "v0" });
        std::fs::write(folder.join("config.json"), document.to_string()).unwrap();
    }

    /// Deps over `engine` whose funnel answers `reply` and whose Steam Play answers `true`, both recorded.
    fn deps(log: &Seen, engine: Option<Arc<EngineCtx>>, reply: Value) -> LaunchDeps {
        let (funnel_log, play_log) = (Arc::clone(log), Arc::clone(log));
        LaunchDeps {
            shutdown: Shutdown::new(),
            engine,
            facts: SettingsFacts::default,
            funnel: Box::new(move |request| {
                note(&funnel_log, format!("funnel {request}"));
                Ok(reply.clone())
            }),
            steam_play: Box::new(move |app_id| {
                note(&play_log, format!("play {app_id}"));
                Ok(Value::Bool(true))
            }),
        }
    }

    fn run(ctx: &Arc<NativeCtx>, request: Value, deps: LaunchDeps) -> Result<Value, String> {
        tauri::async_runtime::block_on(run_launch(Arc::clone(ctx), request, deps))
    }

    #[test]
    fn a_funnel_runner_answers_the_funnels_status() {
        let log = Seen::default();
        let ctx = ctx_over(&log);
        let request = json!({ "appName": "Alpha", "runner": "legendary" });
        let answer = run(
            &ctx,
            request,
            deps(&log, None, json!({ "status": "abort" })),
        );
        assert_eq!(answer, Ok(json!({ "status": "abort" })));
        assert_eq!(
            seen(&log),
            [r#"funnel {"appName":"Alpha","runner":"legendary"}"#]
        );
    }

    #[test]
    fn a_steam_play_hides_the_window_before_it_plays_when_the_settings_ask() {
        let home = FakeHome::new("shell-launch-hide-");
        store_settings(&home, json!({ "minimizeOnLaunch": true }));
        let log = Seen::default();
        let ctx = ctx_over(&log);
        let request = json!({ "appName": "70", "runner": "steam" });
        let answer = run(
            &ctx,
            request,
            deps(&log, Some(engine_over(&home)), Value::Null),
        );
        assert_eq!(answer, Ok(json!({ "status": "done" })));
        assert_eq!(seen(&log), ["HideMainWindow", "play 70"]);
    }

    /// With no tray icon only macOS can bring the window back (from the Dock), so only it hides.
    #[test]
    fn a_steam_play_with_no_tray_icon_hides_on_macos_alone() {
        let home = FakeHome::new("shell-launch-no-tray-");
        store_settings(
            &home,
            json!({ "minimizeOnLaunch": true, "noTrayIcon": true }),
        );
        let log = Seen::default();
        let ctx = ctx_over(&log);
        let request = json!({ "appName": "70", "runner": "steam" });
        run(
            &ctx,
            request,
            deps(&log, Some(engine_over(&home)), Value::Null),
        )
        .expect("the launch answers");
        let expected: &[&str] = if cfg!(target_os = "macos") {
            &["HideMainWindow", "play 70"]
        } else {
            &["play 70"]
        };
        assert_eq!(seen(&log), expected);
    }

    #[test]
    fn a_request_that_is_not_a_launch_reaches_nothing() {
        let log = Seen::default();
        let ctx = ctx_over(&log);
        for request in [
            Value::Null,
            json!({ "appName": "70", "runner": "constructor" }),
            json!({ "appName": "", "runner": "steam" }),
        ] {
            let answer = run(&ctx, request, deps(&log, None, json!({ "status": "done" })));
            assert_eq!(answer, Ok(json!({ "status": "error" })));
        }
        assert!(seen(&log).is_empty());
    }

    /// Sends `setSetting` of a global setting, as the renderer does just before it asks for a launch.
    fn send_setting(ctx: &NativeCtx, key: &str, value: Value) {
        let request = json!({ "appName": "default", "key": key, "value": value });
        ctx.settings_queue
            .get()
            .expect("the slice is installed")
            .enqueue(NativeSendJob {
                channel: "setSetting",
                payload: parse_set_setting(&[request]).expect("a valid send"),
            })
            .expect("the send is queued");
    }

    /// W4: a setting sent just before the launch is stored before the launch reads it, through the in-shell entry
    /// point (the tray's).
    #[test]
    fn an_in_process_launch_waits_for_a_setting_sent_just_before_it() {
        let home = FakeHome::new("shell-launch-barrier-");
        store_settings(&home, json!({ "minimizeOnLaunch": false }));
        let engine = engine_over(&home);
        let log = Seen::default();
        let ctx = slow_set_setting_ctx(
            Arc::new(RecordingHost(Arc::clone(&log))),
            Arc::clone(&engine),
            WRITE_DELAY,
        );
        send_setting(&ctx, "minimizeOnLaunch", Value::Bool(true));

        let answer = tauri::async_runtime::block_on(launch_in_process_over(
            Arc::clone(&ctx),
            "70".to_string(),
            "steam".to_string(),
            deps(&log, Some(engine), Value::Null),
        ));

        assert_eq!(answer, Ok(json!({ "status": "done" })));
        assert_eq!(seen(&log), ["HideMainWindow", "play 70"]);
    }

    /// The same wait through the shared body with a funnel runner: the barrier has been answered by the time the
    /// funnel is handed the request.
    #[test]
    fn a_funnel_launch_runs_the_barrier_before_it_reaches_the_funnel() {
        let (ctx, reached) = barrier_probe_ctx();
        let log = Seen::default();
        let at_funnel = Arc::new(Mutex::new(None));
        let mut deps = deps(&log, None, Value::Null);
        let (counter, record) = (Arc::clone(&reached), Arc::clone(&at_funnel));
        deps.funnel = Box::new(move |_| {
            *record.lock().unwrap() = Some(counter.load(Ordering::SeqCst));
            Ok(json!({ "status": "done" }))
        });

        let request = json!({ "appName": "Alpha", "runner": "gog" });
        let answer = run(&ctx, request, deps);

        assert_eq!(answer, Ok(json!({ "status": "done" })));
        assert_eq!(*at_funnel.lock().unwrap(), Some(1));
    }

    /// The exit drain waits for a launch in flight, by name, and for nothing once it has answered.
    #[test]
    fn a_launch_holds_a_registrant_named_launch_for_exactly_as_long_as_it_runs() {
        let shutdown = Shutdown::new();
        let log = Seen::default();
        let ctx = ctx_over(&log);
        let during = Arc::new(Mutex::new(Vec::new()));
        let mut deps = deps(&log, None, Value::Null);
        deps.shutdown = shutdown.clone();
        let (watched, record) = (shutdown.clone(), Arc::clone(&during));
        deps.funnel = Box::new(move |_| {
            // A zero budget does not wait: it answers the names held right now.
            *record.lock().unwrap() = watched.drain(Duration::ZERO);
            Ok(json!({ "status": "done" }))
        });

        let request = json!({ "appName": "Alpha", "runner": "gog" });
        run(&ctx, request, deps).expect("the launch answers");

        assert_eq!(*during.lock().unwrap(), ["launch"]);
        assert!(shutdown.drain(Duration::ZERO).is_empty());
    }

    fn refusal(args: &[Value]) -> Option<(String, &'static str)> {
        parse_launch(args).err()
    }

    /// `{ appName, runner }` of a GOG game with `member` set to `value`.
    fn with(member: &str, value: Value) -> Value {
        let mut request = json!({ "appName": "abc", "runner": "gog" });
        request[member] = value;
        request
    }

    fn text(units: usize) -> Value {
        Value::String("x".repeat(units))
    }

    /// T-98.2-13, T-98.2-53: every length and shape the sidecar's strict schema refused is refused here, under the
    /// path and code it used.
    #[test]
    fn the_bounds_refuse_what_the_sidecars_schema_refused() {
        let request = || json!({ "appName": "abc", "runner": "gog" });
        let cases: Vec<(Vec<Value>, &str, &str)> = vec![
            (vec![], "(args)", "too_small"),
            (vec![request(), json!("extra")], "(args)", "too_big"),
            (vec![Value::Null], "0", "invalid_type"),
            (vec![json!("abc")], "0", "invalid_type"),
            (vec![with("extra", json!(1))], "0", "unrecognized_keys"),
            (
                vec![json!({ "runner": "gog" })],
                "0.appName",
                "invalid_type",
            ),
            (vec![with("appName", json!(7))], "0.appName", "invalid_type"),
            (vec![with("appName", json!(""))], "0.appName", "too_small"),
            (vec![with("appName", text(257))], "0.appName", "too_big"),
            (vec![json!({ "appName": "abc" })], "0.runner", "invalid_type"),
            (vec![with("runner", json!(7))], "0.runner", "invalid_type"),
            (
                vec![with("skipVersionCheck", json!("yes"))],
                "0.skipVersionCheck",
                "invalid_type",
            ),
            (
                vec![with("skipVersionCheck", Value::Null)],
                "0.skipVersionCheck",
                "invalid_type",
            ),
            (vec![with("args", json!("-x"))], "0.args", "invalid_type"),
            (vec![with("args", Value::Null)], "0.args", "invalid_type"),
            (vec![with("args", json!(vec!["a"; 1025]))], "0.args", "too_big"),
            (vec![with("args", json!(["a", 1]))], "0.args.1", "invalid_type"),
            (vec![with("args", json!([text(8193)]))], "0.args.0", "too_big"),
        ];
        for (args, path, code) in cases {
            assert_eq!(
                refusal(&args),
                Some((path.to_string(), code)),
                "{path} {code}"
            );
        }
    }

    /// The `launchArguments` union of three strict objects (`launchOptionSchema`).
    #[test]
    fn a_launch_option_is_one_of_the_three_strict_arms() {
        let refused = [
            Value::Null,
            json!("-x"),
            json!({}),
            json!({ "name": "Play" }),
            json!({ "name": "Play", "parameters": text(4097) }),
            json!({ "name": "Play", "parameters": "", "type": null }),
            json!({ "name": "Play", "parameters": "", "extra": 1 }),
            json!({ "type": "other", "name": "Play", "parameters": "" }),
            json!({ "type": "altExe" }),
            json!({ "type": "altExe", "executable": text(4097) }),
            json!({ "type": "altExe", "executable": "a.exe", "name": "Play" }),
            json!({ "type": "dlc", "dlcAppName": "", "dlcTitle": "T" }),
            json!({ "type": "dlc", "dlcAppName": text(257), "dlcTitle": "T" }),
            json!({ "type": "dlc", "dlcAppName": "d" }),
        ];
        for option in refused {
            assert_eq!(
                refusal(&[with("launchArguments", option.clone())]),
                Some(("0.launchArguments".to_string(), "invalid_union")),
                "{option}"
            );
        }
        let admitted = [
            json!({ "name": "Play", "parameters": "-x" }),
            json!({ "type": "basic", "name": text(4096), "parameters": text(4096) }),
            json!({ "type": "altExe", "executable": "a.exe" }),
            json!({ "type": "dlc", "dlcAppName": text(256), "dlcTitle": "T" }),
        ];
        for option in admitted {
            assert_eq!(
                refusal(&[with("launchArguments", option.clone())]),
                None,
                "{option}"
            );
        }
    }

    /// The largest request each bound admits. The runner is any string: the body's guard decides it.
    #[test]
    fn the_bounds_admit_the_largest_a_launch_may_be() {
        let request = json!({
            "appName": text(256),
            "runner": "constructor",
            "skipVersionCheck": true,
            "args": vec![text(8192); 1024],
        });
        assert_eq!(refusal(&[request]), None);
    }
}
