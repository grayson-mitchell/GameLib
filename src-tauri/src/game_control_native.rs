//! The game page's control channels answered by the shell (Phase 98.3). `repair` is Verify (98.3-08): a thin adapter
//! over `gamelib_app::repair`, which holds the order and the words.
//!
//! **The Steam arm.** A title installed in its bridge bottle runs the orchestrator's
//! [`run_verify`](gamelib_steambridge::orchestrate::maintenance::run_verify), which sends no frame and takes its own run;
//! else a title with a native manifest runs `steaminstall_validate`; else the body refuses it. **The other stores** run
//! their crate's own `repair`, the body the `rustInvoke` arm ran. Each claims the app's abort id itself, so Stop still
//! ends it.
//!
//! **Threads and exit.** A repair runs on a plain thread (the crates drive runtimes of their own) holding a registrant
//! until it returns. The store runs are helper children, the bridge verify watches the shutdown token and the native
//! validate is a tracked op, so exit ends each of them.

use super::*;

use std::path::PathBuf;

use gamelib_app::repair::{
    repair as repair_body, LineSource, ProgressUpdate, RepairLevel, RepairLine, RepairPorts,
    RepairRequest, Text,
};
use gamelib_app::uninstall::{Runner, StatusUpdate};
use gamelib_core::emitter::FrontendEmitter;
use gamelib_core::shutdown::Shutdown;
use gamelib_engine::ctx::EngineCtx;
use gamelib_log::Prefix;
use gamelib_steambridge::orchestrate::maintenance::run_verify;
use serde_json::{json, Map, Value};

use crate::game_native::{parse_get_game_info, ProdReads, RunnerReads};
use crate::native_router::{invalid_args, on_plain_thread, NativeCtx, NativeFuture};
use crate::settings_native::settings_barrier;
use crate::uninstall_native::is_plain_app_name;

/// The registrant one repair holds from before its thread starts until the body returns.
const REGISTRANT: &str = "app-repair";

/// What a repair answers when a context it needs is not installed yet.
const NOT_READY: &str = "repair:not-ready";

/// What a repair answers once exit has begun: no verify starts then.
const SHUTTING_DOWN: &str = "repair:shutting-down";

/// What a repair calls in the rest of the shell. Production is [`ProdShell`]; a test records the calls and reaches
/// nothing outside its temporary directory. Every method runs on a plain thread of the repair's.
pub(crate) trait RepairShell: Send + Sync {
    /// Whether the online monitor says online.
    fn is_online(&self) -> bool;
    /// The runner's library entry for the game, `None` for one it lacks.
    fn library_entry(&self, runner: &'static str, app_name: &str) -> Option<Value>;
    /// The store's `<runner>_repair` op.
    fn run_store_op(&self, op: &'static str, args: &[Value]) -> Result<Value, String>;
    /// The orchestrator's bridge verify of the title.
    fn bridge_verify(&self, app_id: &str) -> Result<Value, String>;
    /// `steampoll_acf_read_update` of the game's native manifest.
    fn acf_read_update(&self, app_id: &str) -> Result<Value, String>;
    /// `steaminstall_validate`; it blocks until Steam's validation ends or the op is cancelled.
    fn validate(&self, args: &[Value]) -> Result<Value, String>;
    /// The text in the profile's language.
    fn translate(&self, text: &Text) -> String;
    /// Shows an OS notification.
    fn notify(&self, title: &str, body: &str);
}

/// What a repair runs over.
pub(crate) struct RepairEnv {
    /// The user's home, where the bridge bottles are.
    pub(crate) user_home: PathBuf,
    /// The renderer push.
    pub(crate) emitter: Arc<dyn FrontendEmitter>,
    /// Every other call into the shell.
    pub(crate) shell: Arc<dyn RepairShell>,
    /// The native context the settings barrier waits on; without one there is nothing to wait for.
    pub(crate) native: Option<Arc<NativeCtx>>,
    /// Where the registrant is held: `global()` in the app.
    pub(crate) shutdown: Shutdown,
}

/// `RepairPorts` for one game over one env.
struct ProdPorts<'a> {
    env: &'a RepairEnv,
    request: &'a RepairRequest,
}

impl RepairPorts for ProdPorts<'_> {
    fn is_online(&self) -> bool {
        self.env.shell.is_online()
    }

    fn send_status(&self, update: &StatusUpdate) {
        self.env
            .emitter
            .emit("gameStatusUpdate", vec![json!(update)]);
    }

    fn send_progress(&self, update: &ProgressUpdate) {
        self.env.emitter.emit("progressUpdate", vec![json!(update)]);
    }

    fn title(&self) -> String {
        self.env
            .shell
            .library_entry(self.request.runner.as_str(), &self.request.app_name)
            .as_ref()
            .and_then(|entry| entry.get("title"))
            .and_then(Value::as_str)
            .filter(|title| !title.is_empty())
            .unwrap_or(&self.request.app_name)
            .to_string()
    }

    fn notify(&self, title: &str, body: &Text) {
        let body = self.env.shell.translate(body);
        self.env.shell.notify(title, &body);
    }

    fn log(&self, line: &RepairLine) {
        let level = match line.level {
            RepairLevel::Error => gamelib_log::Level::Error,
            RepairLevel::Warning => gamelib_log::Level::Warning,
            RepairLevel::Info => gamelib_log::Level::Info,
        };
        let prefix = match (line.source, self.request.runner) {
            (LineSource::Store, Runner::Gog) => Prefix::Gog,
            (LineSource::Store, Runner::Legendary) => Prefix::Legendary,
            _ => Prefix::Backend,
        };
        gamelib_log::log(prefix, level, &line.message);
    }

    fn store_repair(&self) -> Result<Value, String> {
        let app_name = &self.request.app_name;
        let (op, args) = match self.request.runner {
            Runner::Gog => ("gog_repair", json!(app_name)),
            Runner::Legendary => ("legendary_repair", json!({ "appName": app_name })),
            Runner::Nile => ("nile_repair", json!(app_name)),
            // The body asks only those three.
            Runner::Sideload | Runner::Steam => return Err(NOT_READY.to_string()),
        };
        self.env.shell.run_store_op(op, &[args])
    }

    fn bridge_install(&self) -> bool {
        gamelib_steaminstall::bridge_facts::find_bridge_install_bottle(
            &self.env.user_home,
            &self.request.app_name,
        )
        .is_some()
    }

    fn bridge_verify(&self) -> Result<Value, String> {
        self.env.shell.bridge_verify(&self.request.app_name)
    }

    fn acf_listed(&self) -> bool {
        self.env
            .shell
            .acf_read_update(&self.request.app_name)
            .is_ok_and(|fields| !fields.is_null())
    }

    fn steam_validate(&self) -> Result<Value, String> {
        self.env
            .shell
            .validate(&[json!({ "appId": self.request.app_name })])
    }
}

/// One repair over `env`: the settings barrier, then the whole body on a plain thread holding a registrant until it
/// returns. `Err` is a repair that was not started or did not finish.
pub(crate) async fn repair_with(env: RepairEnv, request: RepairRequest) -> Result<(), String> {
    if let Some(native) = &env.native {
        settings_barrier(native).await?;
    }
    let registrant = env.shutdown.register(REGISTRANT);
    if env.shutdown.token().is_cancelled() {
        return Err(SHUTTING_DOWN.to_string());
    }
    on_plain_thread("repair", move || {
        let _held = registrant;
        repair_body(
            &request,
            &ProdPorts {
                env: &env,
                request: &request,
            },
        );
    })
    .await
}

// ---------------------------------------------------------------------------------------------
// The renderer channel
// ---------------------------------------------------------------------------------------------

/// The path and code of an argument the `repair` channel refuses.
type Rejection = (&'static str, &'static str);

/// Decodes `[appName, runner]`, strictly: the app name is a plain name (1 to 4096 UTF-16 units,
/// [`is_plain_app_name`]) and the runner one of the five.
fn repair_channel_request(args: &[Value]) -> Result<RepairRequest, Rejection> {
    let (app_name, runner) = parse_get_game_info(args)?;
    if !is_plain_app_name(&app_name) {
        return Err(("0", "custom"));
    }
    Ok(RepairRequest {
        app_name,
        runner: Runner::parse(runner).ok_or(("1", "invalid_value"))?,
    })
}

async fn repair_channel<F>(
    args: &[Value],
    run: impl FnOnce(RepairRequest) -> F,
) -> Result<Value, String>
where
    F: std::future::Future<Output = Result<(), String>>,
{
    let request = repair_channel_request(args)
        .map_err(|(path, code)| invalid_args("repair", &[path], &[code]))?;
    run(request).await?;
    Ok(Value::Null)
}

/// `repair`: the renderer's Verify (98.3-08). It resolves once the whole body has run; a failed verify notifies and
/// resolves.
pub(crate) fn repair(ctx: Arc<NativeCtx>, args: Vec<Value>) -> NativeFuture {
    Box::pin(async move {
        repair_channel(&args, |request| async move {
            let engine = engine_dispatch::engine_ctx()
                .cloned()
                .ok_or_else(|| NOT_READY.to_string())?;
            let env = RepairEnv {
                user_home: engine.paths.user_home.clone(),
                emitter: Arc::clone(&engine.emitter),
                shell: Arc::new(ProdShell {
                    engine,
                    host: Arc::clone(&ctx.host),
                }),
                native: Some(ctx),
                shutdown: gamelib_core::shutdown::global().clone(),
            };
            repair_with(env, request).await
        })
        .await
    })
}

// ---------------------------------------------------------------------------------------------
// The production shell
// ---------------------------------------------------------------------------------------------

/// The shell's own bodies, called in process.
struct ProdShell {
    engine: Arc<EngineCtx>,
    host: Arc<dyn NativeHost>,
}

impl RepairShell for ProdShell {
    fn is_online(&self) -> bool {
        self.engine.is_online()
    }

    fn library_entry(&self, runner: &'static str, app_name: &str) -> Option<Value> {
        tauri::async_runtime::block_on(ProdReads.library_entry(runner, app_name))
            .ok()
            .flatten()
    }

    fn run_store_op(&self, op: &'static str, args: &[Value]) -> Result<Value, String> {
        match op {
            "gog_repair" => gog_dispatch::rpc_gog_op(op, args),
            "legendary_repair" => legendary_dispatch::rpc_legendary_op(op, args),
            "nile_repair" => nile_dispatch::rpc_nile_op(op, args),
            _ => Err(NOT_READY.to_string()),
        }
    }

    fn bridge_verify(&self, app_id: &str) -> Result<Value, String> {
        let ctx = crate::bridge_orchestrator::run_ctx().ok_or_else(|| NOT_READY.to_string())?;
        tauri::async_runtime::block_on(run_verify(&ctx, app_id))
    }

    fn acf_read_update(&self, app_id: &str) -> Result<Value, String> {
        let roots = crate::steamlaunch_dispatch::poll_roots_in_process(app_id)
            .ok_or_else(|| NOT_READY.to_string())?;
        steampoll_dispatch::rpc_steampoll_acf_read_update(&[
            json!({ "roots": roots, "appId": app_id, "source": "native" }),
        ])
    }

    fn validate(&self, args: &[Value]) -> Result<Value, String> {
        crate::steaminstall_dispatch::rpc_steaminstall_validate(args)
    }

    fn translate(&self, text: &Text) -> String {
        self.engine
            .i18n
            .t_unescaped(text.key, text.default, &Map::new())
    }

    fn notify(&self, title: &str, body: &str) {
        // The `notify` send's own body: skipped in Steam Deck game mode, delivered off this thread.
        if app_shell_native::run_notify(&self.host, title.to_string(), body.to_string()).is_err() {
            shell_log("repair: the notification could not be shown");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gamelib_testutil::FakeHome;
    use std::fs;
    use std::sync::Mutex;

    const APP: &str = "730";

    /// Keeps every renderer push.
    #[derive(Default)]
    struct Pushes(Mutex<Vec<(String, Value)>>);

    impl FrontendEmitter for Pushes {
        fn emit(&self, channel: &str, args: Vec<Value>) {
            self.0
                .lock()
                .unwrap()
                .push((channel.to_string(), args[0].clone()));
        }
    }

    /// Records every call and answers as scripted.
    #[derive(Default)]
    struct Recording {
        offline: bool,
        manifest: bool,
        calls: Mutex<Vec<(&'static str, Value)>>,
    }

    impl Recording {
        fn record(&self, call: &'static str, args: Value) {
            self.calls.lock().unwrap().push((call, args));
        }
    }

    impl RepairShell for Recording {
        fn is_online(&self) -> bool {
            !self.offline
        }

        fn library_entry(&self, _runner: &'static str, _app_name: &str) -> Option<Value> {
            Some(json!({ "title": "Fixture" }))
        }

        fn run_store_op(&self, op: &'static str, args: &[Value]) -> Result<Value, String> {
            self.record("store", json!([op, args]));
            Ok(json!({ "stdout": "", "stderr": "" }))
        }

        fn bridge_verify(&self, app_id: &str) -> Result<Value, String> {
            self.record("bridge", json!(app_id));
            Ok(json!({ "stdout": "", "stderr": "", "repaired": true }))
        }

        fn acf_read_update(&self, app_id: &str) -> Result<Value, String> {
            self.record("acf", json!(app_id));
            Ok(if self.manifest {
                json!({ "buildid": "1" })
            } else {
                Value::Null
            })
        }

        fn validate(&self, args: &[Value]) -> Result<Value, String> {
            self.record("validate", json!(args));
            Ok(json!({ "stdout": "", "stderr": "" }))
        }

        fn translate(&self, text: &Text) -> String {
            text.default.to_string()
        }

        fn notify(&self, title: &str, body: &str) {
            self.record("notify", json!([title, body]));
        }
    }

    struct Rig {
        home: FakeHome,
        shell: Arc<Recording>,
        pushes: Arc<Pushes>,
        shutdown: Shutdown,
    }

    fn rig(shell: Recording) -> Rig {
        Rig {
            home: FakeHome::new("game-control"),
            shell: Arc::new(shell),
            pushes: Arc::default(),
            shutdown: Shutdown::new(),
        }
    }

    impl Rig {
        fn env(&self) -> RepairEnv {
            RepairEnv {
                user_home: self.home.root().to_path_buf(),
                emitter: Arc::clone(&self.pushes) as Arc<dyn FrontendEmitter>,
                shell: Arc::clone(&self.shell) as Arc<dyn RepairShell>,
                native: None,
                shutdown: self.shutdown.clone(),
            }
        }

        fn run(&self, app_name: &str, runner: Runner) {
            let request = RepairRequest {
                app_name: app_name.to_string(),
                runner,
            };
            tauri::async_runtime::block_on(repair_with(self.env(), request)).unwrap();
        }

        /// The app's own bridge bottle, holding its manifest.
        fn seed_bridge_install(&self) {
            let bottle = self.home.root().join(format!(
                "Library/Application Support/CrossOver/Bottles/GameLibSteamBridge-{APP}"
            ));
            let steamapps = bottle.join("drive_c/Program Files (x86)/Steam/steamapps");
            fs::create_dir_all(&steamapps).unwrap();
            fs::write(bottle.join("cxbottle.conf"), "[Bottle]\n").unwrap();
            fs::write(steamapps.join(format!("appmanifest_{APP}.acf")), "").unwrap();
        }

        fn calls(&self) -> Vec<(&'static str, Value)> {
            self.shell.calls.lock().unwrap().clone()
        }

        fn statuses(&self) -> Vec<String> {
            self.pushes
                .0
                .lock()
                .unwrap()
                .iter()
                .map(|(channel, payload)| {
                    format!("{channel}:{}", payload["status"].as_str().unwrap())
                })
                .collect()
        }
    }

    const FRAMES: [&str; 3] = [
        "gameStatusUpdate:repairing",
        "progressUpdate:repairing",
        "gameStatusUpdate:done",
    ];

    #[test]
    fn game_control_native_a_bridge_install_runs_the_bridge_verify_alone() {
        let rig = rig(Recording {
            manifest: true,
            ..Recording::default()
        });
        rig.seed_bridge_install();
        rig.run(APP, Runner::Steam);
        assert_eq!(
            rig.calls(),
            [
                ("bridge", json!(APP)),
                ("notify", json!(["Fixture", "Repaired damaged files"])),
            ]
        );
        assert_eq!(rig.statuses(), FRAMES);
    }

    #[test]
    fn game_control_native_a_native_manifest_runs_validate() {
        let rig = rig(Recording {
            manifest: true,
            ..Recording::default()
        });
        rig.run(APP, Runner::Steam);
        assert_eq!(
            rig.calls(),
            [
                ("acf", json!(APP)),
                ("validate", json!([{ "appId": APP }])),
                ("notify", json!(["Fixture", "Finished Repairing"])),
            ]
        );
        assert_eq!(rig.statuses(), FRAMES);
    }

    #[test]
    fn game_control_native_neither_install_verifies_nothing() {
        let rig = rig(Recording::default());
        rig.run(APP, Runner::Steam);
        assert_eq!(
            rig.calls(),
            [
                ("acf", json!(APP)),
                ("notify", json!(["Fixture", "Error Repairing"])),
            ]
        );
        assert_eq!(rig.statuses(), FRAMES);
    }

    #[test]
    fn game_control_native_each_store_runs_its_own_op_with_its_own_args() {
        for (runner, op, args) in [
            (Runner::Gog, "gog_repair", json!([APP])),
            (
                Runner::Legendary,
                "legendary_repair",
                json!([{ "appName": APP }]),
            ),
            (Runner::Nile, "nile_repair", json!([APP])),
        ] {
            let rig = rig(Recording::default());
            rig.run(APP, runner);
            assert_eq!(rig.calls()[0], ("store", json!([op, args])), "{op}");
        }
        let rig = rig(Recording::default());
        rig.run(APP, Runner::Sideload);
        assert_eq!(
            rig.calls(),
            [("notify", json!(["Fixture", "Finished Repairing"]))]
        );
    }

    #[test]
    fn game_control_native_an_offline_repair_reaches_nothing() {
        let rig = rig(Recording {
            offline: true,
            ..Recording::default()
        });
        rig.run(APP, Runner::Gog);
        assert!(rig.calls().is_empty());
        assert!(rig.statuses().is_empty());
    }

    #[test]
    fn game_control_native_no_repair_starts_once_exit_has_begun() {
        let rig = rig(Recording::default());
        // A drain cancels the token, as the exit's does.
        rig.shutdown.drain(std::time::Duration::ZERO);
        let request = RepairRequest {
            app_name: APP.to_string(),
            runner: Runner::Gog,
        };
        assert_eq!(
            tauri::async_runtime::block_on(repair_with(rig.env(), request)),
            Err(SHUTTING_DOWN.to_string())
        );
        assert!(rig.calls().is_empty());
    }

    #[test]
    fn game_control_native_the_channel_decodes_an_app_name_and_a_runner_strictly() {
        for bad in [
            vec![],
            vec![json!(APP)],
            vec![json!(""), json!("gog")],
            vec![json!("a/b"), json!("gog")],
            vec![json!(".."), json!("gog")],
            vec![json!(APP), json!("epic")],
            vec![json!(APP), json!(1)],
            vec![json!(1), json!("gog")],
            vec![json!(APP), json!("gog"), json!("more")],
        ] {
            assert!(repair_channel_request(&bad).is_err(), "{bad:?}");
        }
        let request = repair_channel_request(&[json!(APP), json!("sideload")]).unwrap();
        assert_eq!(
            (request.app_name.as_str(), request.runner),
            (APP, Runner::Sideload)
        );
    }
}
