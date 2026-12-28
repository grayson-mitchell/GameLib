//! Play (98.2-05): the one launch body every entry point runs, over `gamelib_app::launch`.
//!
//! [`run_launch`] waits on [`settings_barrier`] before anything reads a setting, so a launch sent just after a
//! settings change uses it, whoever asked for it. The launch then runs on a plain thread: a funnel runner through
//! [`launch_run_over`], a Steam game through the `steamlaunch_play` arm's own body, in process, behind the hide of the
//! main window when the settings ask for it. [`launch`] is the renderer's native invoke, which bounds its input first
//! (98.2-06), and [`launch_in_process`] is the entry point for a caller inside the shell (the tray).
//!
//! **Rust shutdown contract.** The thread is named `launch` and holds a `Registrant` of the same name for as long as
//! the launch lasts, which for the funnel is the whole game session; the funnel and the Steam op watch the token and
//! end their waits when exit begins. Nothing here starts a process or a timer: the funnel and the Steam crate spawn
//! their own through `gamelib-proc`.

use crate::launch_dispatch::{funnel_host, launch_ctx, launch_run_over};
use crate::native_router::{
    invalid_args, on_plain_thread, AppOp, NativeCtx, NativeFuture, NativeHost,
};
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

/// The longest `appName`, the game's or a DLC's, in UTF-16 units (a JavaScript string's length).
const APP_NAME_MAX: usize = 256;
/// The most `args` a launch may carry, and the longest of them in UTF-16 units.
const ARGS_MAX: usize = 1024;
const ARG_MAX: usize = 8192;
/// The longest text of a launch option, in UTF-16 units.
const OPTION_TEXT_MAX: usize = 4096;
/// The members a launch request may have.
const MEMBERS: [&str; 5] = [
    "appName",
    "runner",
    "launchArguments",
    "skipVersionCheck",
    "args",
];

/// A refused renderer argument: the zod path and code the sidecar's schema answered, never the value.
type Rejection = (String, &'static str);

fn refused(path: impl Into<String>, code: &'static str) -> Rejection {
    (path.into(), code)
}

/// A string of at most `max` UTF-16 units.
fn text<'a>(value: Option<&'a Value>, path: &str, max: usize) -> Result<&'a str, Rejection> {
    let Some(Value::String(text)) = value else {
        return Err(refused(path, "invalid_type"));
    };
    if text.encode_utf16().count() > max {
        return Err(refused(path, "too_big"));
    }
    Ok(text)
}

/// Whether `option` is one of the three strict objects a launch option may be.
fn is_launch_option(option: &Value) -> bool {
    let Some(map) = option.as_object() else {
        return false;
    };
    let only = |keys: &[&str]| map.keys().all(|key| keys.contains(&key.as_str()));
    let holds = |key: &str, max: usize| text(map.get(key), key, max).is_ok();
    match map.get("type").map(Value::as_str) {
        None | Some(Some("basic")) => {
            only(&["type", "name", "parameters"])
                && holds("name", OPTION_TEXT_MAX)
                && holds("parameters", OPTION_TEXT_MAX)
        }
        Some(Some("altExe")) => {
            only(&["type", "executable"]) && holds("executable", OPTION_TEXT_MAX)
        }
        Some(Some("dlc")) => {
            only(&["type", "dlcAppName", "dlcTitle"])
                && text(map.get("dlcAppName"), "dlcAppName", APP_NAME_MAX)
                    .is_ok_and(|name| !name.is_empty())
                && holds("dlcTitle", OPTION_TEXT_MAX)
        }
        _ => false,
    }
}

/// Decodes the invoke's arguments as the sidecar's schema did: exactly one object, with no member but [`MEMBERS`] and
/// each within its bound. `runner` is any string here; the body's guard decides which of them launch (T-98.2-13,
/// T-98.2-53).
fn parse_launch(args: &[Value]) -> Result<(), Rejection> {
    let request = match args {
        [] => return Err(refused("(args)", "too_small")),
        [Value::Object(request)] => request,
        [_] => return Err(refused("0", "invalid_type")),
        _ => return Err(refused("(args)", "too_big")),
    };
    if request.keys().any(|key| !MEMBERS.contains(&key.as_str())) {
        return Err(refused("0", "unrecognized_keys"));
    }
    if text(request.get("appName"), "0.appName", APP_NAME_MAX)?.is_empty() {
        return Err(refused("0.appName", "too_small"));
    }
    if !request.get("runner").is_some_and(Value::is_string) {
        return Err(refused("0.runner", "invalid_type"));
    }
    if let Some(option) = request.get("launchArguments") {
        if !is_launch_option(option) {
            return Err(refused("0.launchArguments", "invalid_union"));
        }
    }
    if let Some(skip) = request.get("skipVersionCheck") {
        if !skip.is_boolean() {
            return Err(refused("0.skipVersionCheck", "invalid_type"));
        }
    }
    let Some(launch_args) = request.get("args") else {
        return Ok(());
    };
    let Some(launch_args) = launch_args.as_array() else {
        return Err(refused("0.args", "invalid_type"));
    };
    if launch_args.len() > ARGS_MAX {
        return Err(refused("0.args", "too_big"));
    }
    for (index, arg) in launch_args.iter().enumerate() {
        text(Some(arg), &format!("0.args.{index}"), ARG_MAX)?;
    }
    Ok(())
}

/// The native `launch` invoke (98.2-06), the renderer's Play: the bounds, then [`run_launch`]. It resolves when the
/// launch is over. The launch is on its own thread, so no other invoke of the slice waits for it (T-98.2-14).
pub(crate) fn launch(ctx: Arc<NativeCtx>, args: Vec<Value>) -> NativeFuture {
    launch_over(ctx, args, LaunchDeps::shell)
}

/// [`launch`] over given deps, taken only once the request is admitted. A valid request is always answered a status:
/// a body that did not run (a panic, or exit taking the settings worker) is `error`, never a rejected invoke.
fn launch_over(
    ctx: Arc<NativeCtx>,
    mut args: Vec<Value>,
    deps: impl FnOnce() -> LaunchDeps + Send + 'static,
) -> NativeFuture {
    Box::pin(async move {
        parse_launch(&args)
            .map_err(|(path, code)| invalid_args("launch", &[path.as_str()], &[code]))?;
        match run_launch(ctx, args.swap_remove(0), deps()).await {
            Ok(answer) => Ok(answer),
            Err(_) => {
                shell_log("launch: the launch body did not run to an answer");
                Ok(json!({ "status": "error" }))
            }
        }
    })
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

/// The request a link launch hands [`run_launch`]: the five members the renderer's Play carries, `launchArguments` only when the
/// link named an `altExe` (already resolved inside the install folder by `gamelib_app::links`).
pub(crate) fn link_launch_request(request: &gamelib_app::links::LaunchRequest) -> Value {
    let mut body = json!({
        "appName": request.app_name,
        "runner": request.runner.as_str(),
        "skipVersionCheck": request.skip_version_check,
        "args": request.args,
    });
    if let Some(executable) = &request.alt_exe {
        body["launchArguments"] = json!({ "type": "altExe", "executable": executable });
    }
    body
}

/// A launch a `gamelib://` link asked for, after `gamelib_app::links` placed it and the person confirmed it (98.4-07, D-06). The
/// request is held to the same bounds as the renderer's Play first (a link is attacker-authored), then runs [`run_launch`]; it
/// resolves when the launch is over, with the launch's `status` (`None` when it answered none). The refusal names the zod path
/// and code only, never a value.
pub(crate) async fn launch_link(
    ctx: Arc<NativeCtx>,
    request: &gamelib_app::links::LaunchRequest,
) -> Result<Option<String>, String> {
    launch_link_over(ctx, request, LaunchDeps::shell()).await
}

/// [`launch_link`] over given deps.
async fn launch_link_over(
    ctx: Arc<NativeCtx>,
    request: &gamelib_app::links::LaunchRequest,
    deps: LaunchDeps,
) -> Result<Option<String>, String> {
    let body = link_launch_request(request);
    parse_launch(std::slice::from_ref(&body))
        .map_err(|(path, code)| format!("launch link refused: {path} {code}"))?;
    let answer = run_launch(ctx, body, deps).await?;
    Ok(answer
        .get("status")
        .and_then(Value::as_str)
        .map(str::to_string))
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

    use super::{
        launch_in_process_over, launch_link_over, launch_over, link_launch_request, parse_launch,
        run_launch, LaunchDeps,
    };
    use crate::native_router::{AppOp, NativeCtx, NativeHost, NativeRouter, NativeSendJob};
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
            (
                vec![json!({ "appName": "abc" })],
                "0.runner",
                "invalid_type",
            ),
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
            (
                vec![with("args", json!(vec!["a"; 1025]))],
                "0.args",
                "too_big",
            ),
            (
                vec![with("args", json!(["a", 1]))],
                "0.args.1",
                "invalid_type",
            ),
            (
                vec![with("args", json!([text(8193)]))],
                "0.args.0",
                "too_big",
            ),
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

    /// Why a link must ask whether the app exits (`gamelib_app::links`): a launch the exit refused reaches it as the plain
    /// status `error`, the same answer a failed launch gives, so no error text is left to read.
    #[test]
    fn a_launch_refused_by_the_exit_reaches_a_link_as_a_plain_error_status() {
        let log = Seen::default();
        let mut refused = deps(&log, None, Value::Null);
        refused.funnel = Box::new(|_| Err("launch_run:shutdown".to_string()));
        let request = gamelib_app::links::LaunchRequest {
            app_name: "Alpha".to_string(),
            runner: gamelib_app::uninstall::Runner::Gog,
            skip_version_check: false,
            args: Vec::new(),
            alt_exe: None,
        };
        let answer =
            tauri::async_runtime::block_on(launch_link_over(ctx_over(&log), &request, refused));
        assert_eq!(answer, Ok(Some("error".to_string())));
    }

    /// The renderer's invoke answers the funnel's status, and a body that did not run answers `error`.
    #[test]
    fn the_native_invoke_answers_a_status_and_never_rejects_a_launch_that_failed() {
        let log = Seen::default();
        let ctx = ctx_over(&log);
        let request = || vec![json!({ "appName": "Alpha", "runner": "gog" })];
        let done = deps(&log, None, json!({ "status": "abort" }));
        let answer =
            tauri::async_runtime::block_on(launch_over(Arc::clone(&ctx), request(), move || done));
        assert_eq!(answer, Ok(json!({ "status": "abort" })));

        let mut broken = deps(&log, None, Value::Null);
        broken.funnel = Box::new(|_| panic!("the funnel broke"));
        let answer = tauri::async_runtime::block_on(launch_over(ctx, request(), move || broken));
        assert_eq!(answer, Ok(json!({ "status": "error" })));
    }

    /// T-98.2-14: a launch lasts as long as the game, on a thread of its own, so another invoke of its slice answers
    /// while it is held.
    #[test]
    fn another_invoke_on_the_slice_answers_while_a_launch_is_held() {
        const WAIT: Duration = Duration::from_secs(10);
        let log = Seen::default();
        let router = NativeRouter::with_shutdown(ctx_over(&log), Shutdown::new());
        let (reached, at_funnel) = std::sync::mpsc::channel();
        let (release, held) = std::sync::mpsc::channel::<()>();
        let mut deps = deps(&log, None, Value::Null);
        deps.funnel = Box::new(move |_| {
            let thread = std::thread::current().name().map(str::to_string);
            reached.send(thread).map_err(|e| e.to_string())?;
            held.recv_timeout(WAIT).map_err(|e| e.to_string())?;
            Ok(json!({ "status": "done" }))
        });
        let request = vec![json!({ "appName": "Alpha", "runner": "gog" })];
        let launch = tauri::async_runtime::spawn(launch_over(router.ctx(), request, move || deps));
        let thread = at_funnel
            .recv_timeout(WAIT)
            .expect("the launch reaches the funnel");
        assert_eq!(thread.as_deref(), Some("launch"));

        let other = router
            .invoke_handler("steamAdoptionStatus")
            .expect("a channel of the slice");
        let answer = tauri::async_runtime::block_on(other(router.ctx(), vec![json!("570")]));
        assert!(answer.is_ok(), "{answer:?}");

        release.send(()).expect("the launch is still held");
        let answer = tauri::async_runtime::block_on(launch).expect("the task joins");
        assert_eq!(answer, Ok(json!({ "status": "done" })));
    }

    fn link_request(alt_exe: Option<&str>, args: &[&str]) -> gamelib_app::links::LaunchRequest {
        gamelib_app::links::LaunchRequest {
            app_name: "Alpha".to_string(),
            runner: gamelib_app::uninstall::Runner::Gog,
            skip_version_check: true,
            args: args.iter().map(ToString::to_string).collect(),
            alt_exe: alt_exe.map(str::to_string),
        }
    }

    #[test]
    fn a_link_launch_carries_its_args_and_alt_exe_to_the_funnel() {
        let log = Seen::default();
        let ctx = ctx_over(&log);
        let request = link_request(Some("/games/Alpha/other.exe"), &["--one", "two"]);
        let answer = tauri::async_runtime::block_on(launch_link_over(
            Arc::clone(&ctx),
            &request,
            deps(&log, None, json!({ "status": "done" })),
        ));
        assert_eq!(answer, Ok(Some("done".to_string())));
        let funnel = seen(&log)
            .into_iter()
            .find(|line| line.starts_with("funnel "))
            .expect("the funnel ran");
        let sent: Value = serde_json::from_str(&funnel["funnel ".len()..]).unwrap();
        assert_eq!(sent["appName"], "Alpha");
        assert_eq!(sent["runner"], "gog");
        assert_eq!(sent["skipVersionCheck"], true);
        assert_eq!(sent["args"], json!(["--one", "two"]));
        assert_eq!(
            sent["launchArguments"],
            json!({ "type": "altExe", "executable": "/games/Alpha/other.exe" })
        );
    }

    #[test]
    fn a_link_launch_without_an_alt_exe_names_no_launch_option() {
        let body = link_launch_request(&link_request(None, &[]));
        assert!(body.get("launchArguments").is_none());
        assert_eq!(body["args"], json!([]));
    }

    #[test]
    fn a_link_launch_over_the_renderer_bounds_is_refused_before_the_funnel() {
        let log = Seen::default();
        let ctx = ctx_over(&log);
        let long = "x".repeat(super::ARG_MAX + 1);
        let request = link_request(None, &[long.as_str()]);
        let answer = tauri::async_runtime::block_on(launch_link_over(
            ctx,
            &request,
            deps(&log, None, json!({ "status": "done" })),
        ));
        let error = answer.expect_err("an oversized argument is refused");
        assert!(
            !error.contains('x'),
            "the refusal never echoes a value: {error}"
        );
        assert!(seen(&log).iter().all(|line| !line.starts_with("funnel ")));
    }
}
