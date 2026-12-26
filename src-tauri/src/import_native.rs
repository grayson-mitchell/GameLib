//! The production Rust import (98.2-12, ROADMAP 98.2 SC2): `gamelib_app::import` over the shell's ports.
//!
//! One body, [`import_with`], runs the whole import for every runner: the settings barrier, then one plain thread holding
//! a `Shutdown` registrant, which asks Epic's status, runs the store's import, writes the engine or Wine choice and pushes
//! the dialogs, the notification and the statuses itself. The settings context and the frontend sink come in through
//! [`ImportEnv`], and every call into the rest of the shell goes through [`ImportShell`], so a test runs the whole thing
//! over a temporary directory. [`import_in_process`] builds the env from the running app. [`import_game`] is the
//! renderer's `importGame` channel over it (98.2-13): a strict decode of its one object, then the body.
//!
//! The runner ops, the queue and the Epic check are the shell's own `rustInvoke` bodies, called in process. The shortcuts
//! add is the download manager's post-run adder, which runs on its own under its own registrant.
//!
//! No log line names a path or a title.

use super::*;

use gamelib_app::files::Flavour;
use gamelib_app::import::{DialogText, ImportPorts, ImportRequest, Imported, RunnerImport, Text};
use gamelib_app::uninstall::{Runner, StatusUpdate};
use gamelib_core::emitter::FrontendEmitter;
use gamelib_core::shutdown::Shutdown;
use gamelib_engine::config::import_engine_settings;
use gamelib_engine::ctx::EngineCtx;
use gamelib_engine::settings_write::write_game_config;
use serde_json::{json, Map, Value};

use crate::game_native::{ProdReads, RunnerReads};
use crate::in_app_dialog::{DialogFrame, RaisePolicy};
use crate::native_router::{invalid_args, on_plain_thread, NativeCtx, NativeFuture};
use crate::settings_native::settings_barrier;
use crate::sideload_dispatch::{install_platform, non_empty_text, text_within};
use crate::steamlaunch_dispatch::decode_provision_wine;

/// The registrant one import holds from before its thread starts until the body returns.
pub(crate) const REGISTRANT: &str = "app-import";

/// What an import answers when the engine context is not installed yet.
const NOT_READY: &str = "import:not-ready";

/// What an import answers once exit has begun: no store run starts then.
const SHUTTING_DOWN: &str = "import:shutting-down";

/// What an import calls in the rest of the shell. Production is [`ProdShell`]; a test records the calls and reaches
/// nothing outside its temporary directory.
pub(crate) trait ImportShell: Send + Sync {
    /// The runner's library entry for the game, `None` for one it lacks.
    fn library_entry(&self, runner: &'static str, app_name: &str) -> Option<Value>;
    /// `launch_epic_service_offline` for the Epic Games Store.
    fn epic_offline(&self) -> Result<Value, String>;
    /// The store's `<runner>_import` op.
    fn run_store_op(&self, op: &'static str, args: &[Value]) -> Result<Value, String>;
    /// `downloads_info`.
    fn queue_info(&self) -> Result<Value, String>;
    /// `downloads_enqueue`.
    fn enqueue(&self, element: &Value) -> Result<(), String>;
    /// Starts the store's shortcuts add.
    fn add_shortcuts(&self, runner: &'static str, app_name: &str);
    /// Shows an OS notification.
    fn notify(&self, title: &str, body: &str);
    /// Brings the main window forward.
    fn raise_window(&self);
}

/// What an import reads and writes, and the sinks it answers through.
pub(crate) struct ImportEnv {
    /// The settings context: the game's settings and the dialog catalogue.
    pub(crate) engine: Arc<EngineCtx>,
    /// The renderer push.
    pub(crate) emitter: Arc<dyn FrontendEmitter>,
    /// Every other call into the shell.
    pub(crate) shell: Arc<dyn ImportShell>,
    /// The native context the settings barrier waits on; without one there is nothing to wait for.
    pub(crate) native: Option<Arc<NativeCtx>>,
    /// Where the registrant is held: `global()` in the app.
    pub(crate) shutdown: Shutdown,
}

impl ImportEnv {
    /// The env over the running app.
    fn production(engine: Arc<EngineCtx>, native: Option<Arc<NativeCtx>>) -> ImportEnv {
        ImportEnv {
            emitter: Arc::clone(&engine.emitter),
            shell: Arc::new(ProdShell {
                engine: Arc::clone(&engine),
                host: native.as_ref().map(|native| Arc::clone(&native.host)),
            }),
            engine,
            native,
            shutdown: gamelib_core::shutdown::global().clone(),
        }
    }
}

/// `ImportPorts` for one game over one env.
struct ProdPorts<'a> {
    env: &'a ImportEnv,
    request: &'a ImportRequest,
}

impl ImportPorts for ProdPorts<'_> {
    fn flavour(&self) -> Flavour {
        if cfg!(windows) {
            Flavour::Win32
        } else {
            Flavour::Posix
        }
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

    fn epic_offline(&self) -> Result<bool, String> {
        Ok(self.env.shell.epic_offline()?.as_bool() == Some(true))
    }

    fn run_import(&self, call: &RunnerImport<'_>) -> Result<Value, String> {
        let (op, args) = match call {
            RunnerImport::Legendary {
                app_name,
                folder_path,
                platform,
            } => (
                "legendary_import",
                vec![json!({
                    "appName": app_name,
                    "folderPath": folder_path,
                    "platform": platform,
                })],
            ),
            RunnerImport::Gog {
                app_name,
                folder_path,
            } => ("gog_import", vec![json!(app_name), json!(folder_path)]),
            RunnerImport::Nile {
                app_name,
                folder_path,
            } => ("nile_import", vec![json!(app_name), json!(folder_path)]),
        };
        self.env.shell.run_store_op(op, &args)
    }

    fn queue_info(&self) -> Result<Value, String> {
        self.env.shell.queue_info()
    }

    fn enqueue(&self, element: &Value) -> Result<(), String> {
        self.env.shell.enqueue(element)
    }

    fn add_shortcuts(&self) {
        self.env
            .shell
            .add_shortcuts(self.request.runner.as_str(), &self.request.app_name);
    }

    fn engine_settings(&self, request: &ImportRequest) -> Option<Map<String, Value>> {
        let engine_override = request
            .engine_override
            .as_deref()
            .map_or(Value::Null, |id| json!(id));
        match import_engine_settings(
            &json!(request.runner.as_str()),
            &json!(request.app_name),
            &engine_override,
        ) {
            Some(Value::Object(settings)) => Some(settings),
            _ => None,
        }
    }

    // D-981-01: the writer merges these keys, and no others, into what the game has stored.
    fn write_settings(&self, config: &Map<String, Value>) -> Result<(), String> {
        write_game_config(&self.env.engine, &self.request.app_name, config)
            .map_err(|refusal| format!("import: {refusal:?}"))
    }

    fn send_status(&self, update: &StatusUpdate) {
        self.env
            .emitter
            .emit("gameStatusUpdate", vec![json!(update)]);
    }

    fn show_dialog(&self, dialog: &DialogText, title_param: Option<&str>) {
        let mut params = Map::new();
        if let Some(title) = title_param {
            params.insert("title".to_string(), json!(title));
        }
        // `t`, not `t_unescaped`: an ERROR frame is HTML-decoded by the renderer.
        let text = |text: Text| self.env.engine.i18n.t(text.key, text.default, &params);
        let frame = DialogFrame::new(&text(dialog.title), &text(dialog.message), "ERROR");
        // The shared rule: the window is raised only when GameLib hid it (the TS `raiseMainWindowForInAppDialog`).
        in_app_dialog::show(
            self.env.emitter.as_ref(),
            &frame,
            RaisePolicy::IfHiddenByGameLib,
            &|| self.env.shell.raise_window(),
        );
    }

    fn notify(&self, title: &str, body: &Text) {
        let body = self
            .env
            .engine
            .i18n
            .t_unescaped(body.key, body.default, &Map::new());
        self.env.shell.notify(title, &body);
    }

    fn warn(&self, line: &str) {
        shell_log(line);
    }
}

// ---------------------------------------------------------------------------------------------
// The body
// ---------------------------------------------------------------------------------------------

/// One import over `env`: the settings barrier, then the whole orchestration on a plain thread (the store ops drive the
/// runtime themselves) holding a registrant until it returns.
pub(crate) async fn import_with(
    env: ImportEnv,
    request: ImportRequest,
) -> Result<Imported, String> {
    if let Some(native) = &env.native {
        settings_barrier(native).await?;
    }
    let registrant = env.shutdown.register(REGISTRANT);
    if env.shutdown.token().is_cancelled() {
        return Err(SHUTTING_DOWN.to_string());
    }
    on_plain_thread("import", move || {
        let _held = registrant;
        gamelib_app::import::import(
            &request,
            &ProdPorts {
                env: &env,
                request: &request,
            },
        )
    })
    .await?
}

/// The native context the boot built.
static NATIVE: OnceLock<Arc<NativeCtx>> = OnceLock::new();

/// Keeps the native context for [`import_in_process`]. Called once from `run_setup`; a second call is ignored.
pub(crate) fn install(native: Arc<NativeCtx>) {
    let _ = NATIVE.set(native);
}

/// [`import_with`] over the running app.
pub(crate) async fn import_in_process(request: ImportRequest) -> Result<Imported, String> {
    let engine = engine_dispatch::engine_ctx()
        .cloned()
        .ok_or_else(|| NOT_READY.to_string())?;
    import_with(
        ImportEnv::production(engine, NATIVE.get().cloned()),
        request,
    )
    .await
}

// ---------------------------------------------------------------------------------------------
// The renderer channel
// ---------------------------------------------------------------------------------------------

/// The path and code of an argument the `importGame` channel refuses.
type Rejection = (&'static str, &'static str);

/// The members of the renderer's `importGame` object; any other is refused.
const MEMBERS: [&str; 8] = [
    "appName",
    "path",
    "runner",
    "platform",
    "winePrefix",
    "wineVersion",
    "wineCrossoverBottle",
    "engineOverride",
];

/// An optional string member of at most `max` characters (code points, as the retired zod schema counted them).
fn optional_text(
    object: &Map<String, Value>,
    key: &str,
    path: &'static str,
    max: usize,
) -> Result<Option<String>, Rejection> {
    match object.get(key) {
        None => Ok(None),
        Some(value @ Value::String(text)) if text_within(value, max) => Ok(Some(text.clone())),
        Some(Value::String(_)) => Err((path, "too_big")),
        Some(_) => Err((path, "invalid_type")),
    }
}

/// Decodes the one object of `importGame`, strictly: a non-empty `appName` and a `path` of at most 4096 characters, one
/// of the five runners, a platform word, and the optional Wine and engine choices. `path` is deliberately not checked
/// for shape here: the body refuses it with a dialog and the `done` status (T-34.6-31). `wineVersion` passes through as
/// sent once it has the engine's shape.
fn import_channel_request(args: &[Value]) -> Result<ImportRequest, Rejection> {
    let object = match args {
        [Value::Object(object)] => object,
        [] | [_] => return Err(("0", "invalid_type")),
        _ => return Err(("(args)", "too_big")),
    };
    if object.keys().any(|key| !MEMBERS.contains(&key.as_str())) {
        return Err(("0", "unrecognized_keys"));
    }
    let app_name = match object.get("appName") {
        Some(value @ Value::String(name)) if non_empty_text(value) => name.clone(),
        Some(Value::String(name)) if name.is_empty() => return Err(("0.appName", "too_small")),
        Some(Value::String(_)) => return Err(("0.appName", "too_big")),
        _ => return Err(("0.appName", "invalid_type")),
    };
    let path = optional_text(object, "path", "0.path", 4096)?.ok_or(("0.path", "invalid_type"))?;
    let runner = match object.get("runner").and_then(Value::as_str) {
        Some("gog") => Runner::Gog,
        Some("legendary") => Runner::Legendary,
        Some("nile") => Runner::Nile,
        Some("sideload") => Runner::Sideload,
        Some("steam") => Runner::Steam,
        _ => return Err(("0.runner", "invalid_value")),
    };
    let platform = match object.get("platform") {
        Some(value @ Value::String(word)) if install_platform(value) => word.clone(),
        _ => return Err(("0.platform", "invalid_value")),
    };
    let wine_version = match object.get("wineVersion") {
        None => None,
        Some(wine) => {
            decode_provision_wine(wine)?;
            Some(wine.clone())
        }
    };
    Ok(ImportRequest {
        app_name,
        runner,
        path,
        platform,
        wine_prefix: optional_text(object, "winePrefix", "0.winePrefix", 4096)?,
        wine_version,
        wine_crossover_bottle: optional_text(
            object,
            "wineCrossoverBottle",
            "0.wineCrossoverBottle",
            1024,
        )?,
        engine_override: optional_text(object, "engineOverride", "0.engineOverride", 256)?,
    })
}

/// `importGame` over the body `run`: decode, run, answer `{ status }`.
async fn import_channel<F>(
    args: &[Value],
    run: impl FnOnce(ImportRequest) -> F,
) -> Result<Value, String>
where
    F: std::future::Future<Output = Result<Imported, String>>,
{
    let request = import_channel_request(args)
        .map_err(|(path, code)| invalid_args("importGame", &[path], &[code]))?;
    Ok(run(request).await?.reply())
}

/// `importGame`: the renderer's Import (98.2-13). It resolves once the whole body has run; a rejected path or a failed
/// Epic status check rejects.
pub(crate) fn import_game(_ctx: Arc<NativeCtx>, args: Vec<Value>) -> NativeFuture {
    Box::pin(async move { import_channel(&args, import_in_process).await })
}

// ---------------------------------------------------------------------------------------------
// The production shell
// ---------------------------------------------------------------------------------------------

/// The shell's own bodies, called in process. Every method here runs on the import's plain thread.
struct ProdShell {
    engine: Arc<EngineCtx>,
    host: Option<Arc<dyn NativeHost>>,
}

impl ImportShell for ProdShell {
    fn library_entry(&self, runner: &'static str, app_name: &str) -> Option<Value> {
        tauri::async_runtime::block_on(ProdReads.library_entry(runner, app_name))
            .ok()
            .flatten()
    }

    fn epic_offline(&self) -> Result<Value, String> {
        launch_dispatch::rpc_launch_epic_service_offline(&[])
    }

    fn run_store_op(&self, op: &'static str, args: &[Value]) -> Result<Value, String> {
        match op {
            "legendary_import" => legendary_dispatch::rpc_legendary_op(op, args),
            "gog_import" => gog_dispatch::rpc_gog_op(op, args),
            "nile_import" => nile_dispatch::rpc_nile_op(op, args),
            _ => Err(NOT_READY.to_string()),
        }
    }

    fn queue_info(&self) -> Result<Value, String> {
        downloads_dispatch::rpc_downloads_info(&[])
    }

    fn enqueue(&self, element: &Value) -> Result<(), String> {
        downloads_dispatch::rpc_downloads_enqueue(std::slice::from_ref(element)).map(|_| ())
    }

    fn add_shortcuts(&self, runner: &'static str, app_name: &str) {
        downloads_runners::add_import_shortcuts(runner, app_name);
    }

    fn notify(&self, title: &str, body: &str) {
        match (&self.host, &self.engine.ui) {
            // The `notify` send's own body: skipped in Steam Deck game mode, delivered off this thread.
            (Some(host), _) => {
                if app_shell_native::run_notify(host, title.to_string(), body.to_string()).is_err()
                {
                    shell_log("import: the notification could not be shown");
                }
            }
            (None, Some(ui)) => ui.notify(title, body),
            (None, None) => {}
        }
    }

    fn raise_window(&self) {
        if let Some(ui) = &self.engine.ui {
            ui.raise_main_window();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::legendary_dispatch::tests::launch_over;
    use gamelib_app::uninstall::Runner;
    use gamelib_engine::config::read_stored_game_config;
    use gamelib_testutil::FakeHome;
    use std::fs;
    use std::sync::Mutex;

    /// Keeps every renderer push.
    #[derive(Default)]
    struct Frames(Mutex<Vec<(String, Vec<Value>)>>);

    impl FrontendEmitter for Frames {
        fn emit(&self, channel: &str, args: Vec<Value>) {
            self.0.lock().unwrap().push((channel.to_string(), args));
        }
    }

    impl Frames {
        fn on(&self, channel: &str) -> Vec<Vec<Value>> {
            self.0
                .lock()
                .unwrap()
                .iter()
                .filter(|(name, _)| name == channel)
                .map(|(_, args)| args.clone())
                .collect()
        }

        fn statuses(&self) -> Vec<String> {
            self.on("gameStatusUpdate")
                .iter()
                .map(|args| args[0]["status"].as_str().unwrap().to_string())
                .collect()
        }
    }

    /// Records every call and answers a scripted reply; it runs no runner and writes nothing.
    struct TestShell {
        calls: Mutex<Vec<(String, Value)>>,
        epic: Mutex<Value>,
        store_reply: Mutex<Result<Value, String>>,
        shutdown: Shutdown,
        held_during_store_op: Mutex<Vec<&'static str>>,
    }

    impl TestShell {
        fn record(&self, name: &str, value: Value) {
            self.calls.lock().unwrap().push((name.to_string(), value));
        }

        fn names(&self) -> Vec<String> {
            self.calls
                .lock()
                .unwrap()
                .iter()
                .map(|(name, _)| name.clone())
                .collect()
        }

        fn called(&self, name: &str) -> Vec<Value> {
            self.calls
                .lock()
                .unwrap()
                .iter()
                .filter(|(call, _)| call == name)
                .map(|(_, value)| value.clone())
                .collect()
        }
    }

    impl ImportShell for TestShell {
        fn library_entry(&self, _runner: &'static str, app_name: &str) -> Option<Value> {
            (app_name != "untitled").then(|| json!({ "title": "Test Game" }))
        }

        fn epic_offline(&self) -> Result<Value, String> {
            self.record("epic", Value::Null);
            Ok(self.epic.lock().unwrap().clone())
        }

        fn run_store_op(&self, op: &'static str, args: &[Value]) -> Result<Value, String> {
            self.record(op, Value::Array(args.to_vec()));
            *self.held_during_store_op.lock().unwrap() = self.shutdown.drain(Duration::ZERO);
            self.store_reply.lock().unwrap().clone()
        }

        fn queue_info(&self) -> Result<Value, String> {
            self.record("queue_info", Value::Null);
            Ok(json!({ "elements": [] }))
        }

        fn enqueue(&self, element: &Value) -> Result<(), String> {
            self.record("enqueue", element.clone());
            Ok(())
        }

        fn add_shortcuts(&self, runner: &'static str, app_name: &str) {
            self.record("shortcuts", json!([runner, app_name]));
        }

        fn notify(&self, title: &str, body: &str) {
            self.record("notify", json!([title, body]));
        }

        fn raise_window(&self) {
            self.record("raise", Value::Null);
        }
    }

    /// One temporary profile: the settings root, a recording shell and the renderer pushes.
    struct Rig {
        home: FakeHome,
        engine: Arc<EngineCtx>,
        shell: Arc<TestShell>,
        frames: Arc<Frames>,
    }

    impl Rig {
        fn new() -> Rig {
            let home = FakeHome::new("gamelib-import-");
            let root = home.root().to_path_buf();
            fs::write(
                root.join("config.json"),
                json!({ "defaultSettings": {}, "version": "v0" }).to_string(),
            )
            .unwrap();
            let engine = Arc::clone(&launch_over(&root).engine);
            Rig {
                home,
                engine,
                shell: Arc::new(TestShell {
                    calls: Mutex::new(Vec::new()),
                    epic: Mutex::new(json!(false)),
                    store_reply: Mutex::new(Ok(json!({ "stdout": "", "stderr": "" }))),
                    shutdown: Shutdown::new(),
                    held_during_store_op: Mutex::new(Vec::new()),
                }),
                frames: Arc::default(),
            }
        }

        fn env(&self) -> ImportEnv {
            ImportEnv {
                engine: Arc::clone(&self.engine),
                emitter: Arc::clone(&self.frames) as Arc<dyn FrontendEmitter>,
                shell: Arc::clone(&self.shell) as Arc<dyn ImportShell>,
                native: None,
                shutdown: self.shell.shutdown.clone(),
            }
        }

        /// A request for a folder under the temporary root.
        fn request(&self, runner: Runner, app_name: &str) -> ImportRequest {
            ImportRequest {
                app_name: app_name.to_string(),
                runner,
                path: self
                    .home
                    .root()
                    .join("Games")
                    .join("Own")
                    .to_string_lossy()
                    .into_owned(),
                platform: "Windows".to_string(),
                wine_prefix: None,
                wine_version: None,
                wine_crossover_bottle: None,
                engine_override: None,
            }
        }

        fn run(&self, request: ImportRequest) -> Result<Imported, String> {
            tauri::async_runtime::block_on(import_with(self.env(), request))
        }
    }

    /// The `importGame` object the renderer's dialog sends, over `path`.
    fn channel_args(path: &str) -> Value {
        json!({
            "appName": "g1",
            "path": path,
            "runner": "gog",
            "platform": "windows",
            "winePrefix": "/prefixes/own",
            "wineVersion": wine(),
            "wineCrossoverBottle": "own",
        })
    }

    fn channel(rig: &Rig, args: &[Value]) -> Result<Value, String> {
        tauri::async_runtime::block_on(import_channel(args, |request| {
            import_with(rig.env(), request)
        }))
    }

    #[test]
    fn the_channel_decodes_every_member_and_answers_through_the_body() {
        let rig = Rig::new();
        let path = rig.request(Runner::Gog, "g1").path;

        let request = import_channel_request(&[channel_args(&path)]).unwrap();
        assert_eq!(request.app_name, "g1");
        assert_eq!(request.runner, Runner::Gog);
        assert_eq!(request.path, path);
        assert_eq!(request.platform, "windows");
        assert_eq!(request.wine_prefix.as_deref(), Some("/prefixes/own"));
        assert_eq!(request.wine_version, Some(wine()));
        assert_eq!(request.wine_crossover_bottle.as_deref(), Some("own"));
        assert_eq!(request.engine_override, None);

        assert_eq!(
            channel(&rig, &[channel_args(&path)]),
            Ok(json!({ "status": "done" }))
        );
        assert_eq!(rig.shell.called("gog_import"), [json!(["g1", path])]);
        assert_eq!(rig.stored("g1")["winePrefix"], json!("/prefixes/own"));
        assert_eq!(rig.frames.statuses(), ["importing", "done"]);
    }

    #[test]
    fn the_channel_rejects_a_bad_path_with_the_dialog_and_done() {
        let rig = Rig::new();
        assert_eq!(
            channel(&rig, &[channel_args("games/own")]),
            Err(gamelib_app::import::REJECTED_PATH.to_string())
        );
        assert_eq!(rig.frames.on("showDialog").len(), 1);
        assert_eq!(rig.frames.statuses(), ["done"]);
        assert_eq!(rig.shell.names(), Vec::<String>::new());
    }

    #[test]
    fn the_channel_keeps_the_boundary_checks_of_the_retired_schema() {
        let base = |edit: &dyn Fn(&mut Map<String, Value>)| {
            let mut object = channel_args("/games/own").as_object().unwrap().clone();
            edit(&mut object);
            import_channel_request(&[Value::Object(object)]).map(|_| ())
        };
        let set = |key: &'static str, value: Value| {
            base(&move |object| {
                object.insert(key.to_string(), value.clone());
            })
        };
        assert_eq!(base(&|_| {}), Ok(()));
        // Lengths are counted in characters: 4096 two-unit characters pass.
        assert_eq!(set("appName", json!("\u{1F600}".repeat(4096))), Ok(()));
        assert_eq!(set("path", json!("")), Ok(()));
        let long = |len: usize| json!("a".repeat(len));
        for (key, value, path, code) in [
            ("appName", json!(""), "0.appName", "too_small"),
            ("appName", long(4097), "0.appName", "too_big"),
            ("appName", json!(7), "0.appName", "invalid_type"),
            ("path", long(4097), "0.path", "too_big"),
            ("path", json!(null), "0.path", "invalid_type"),
            ("runner", json!("epic"), "0.runner", "invalid_value"),
            ("platform", json!("Amiga"), "0.platform", "invalid_value"),
            ("winePrefix", long(4097), "0.winePrefix", "too_big"),
            ("winePrefix", json!(null), "0.winePrefix", "invalid_type"),
            ("wineVersion", json!(null), "0.wineVersion", "invalid_type"),
            (
                "wineVersion",
                json!({ "name": "x", "type": "wine" }),
                "0.wineVersion.bin",
                "invalid_type",
            ),
            (
                "wineCrossoverBottle",
                long(1025),
                "0.wineCrossoverBottle",
                "too_big",
            ),
            ("engineOverride", long(257), "0.engineOverride", "too_big"),
            ("extra", json!(1), "0", "unrecognized_keys"),
        ] {
            assert_eq!(set(key, value), Err((path, code)), "{key}");
        }
        for key in ["appName", "path", "runner", "platform"] {
            assert!(
                base(&|object| {
                    object.remove(key);
                })
                .is_err(),
                "{key} is required"
            );
        }
        for args in [vec![], vec![json!(null)], vec![json!("a")]] {
            assert!(import_channel_request(&args).is_err(), "{args:?}");
        }
        let two = [channel_args("/games/own"), json!(1)];
        assert_eq!(
            import_channel_request(&two).map(|_| ()),
            Err(("(args)", "too_big"))
        );
    }

    /// The catalogue's English value and the default beside each key must say the same (T-34.6-52).
    #[test]
    fn the_dialog_defaults_agree_with_the_gamelib_catalogue() {
        use gamelib_app::import::{PATH_REJECTED, SETTINGS_SAVE_FAILED};
        let catalogue: Value =
            serde_json::from_str(include_str!("../../public/locales/en/gamelib.json")).unwrap();
        for text in [
            PATH_REJECTED.title,
            PATH_REJECTED.message,
            SETTINGS_SAVE_FAILED.title,
            SETTINGS_SAVE_FAILED.message,
        ] {
            let pointer = format!(
                "/{}",
                text.key
                    .strip_prefix("gamelib:")
                    .expect("a gamelib key")
                    .replace('.', "/")
            );
            assert_eq!(
                catalogue.pointer(&pointer).and_then(Value::as_str),
                Some(text.default),
                "{}",
                text.key
            );
        }
    }

    #[test]
    fn a_rejected_path_shows_the_error_dialog_pushes_done_and_calls_no_runner() {
        for path in ["", "games/own", "/tmp/games/../own"] {
            let rig = Rig::new();
            let mut request = rig.request(Runner::Gog, "g1");
            request.path = path.to_string();
            assert_eq!(
                rig.run(request),
                Err(gamelib_app::import::REJECTED_PATH.to_string()),
                "{path}"
            );
            let dialogs = rig.frames.on("showDialog");
            assert_eq!(dialogs.len(), 1, "{path}");
            assert_eq!(dialogs[0][0], "Can't use that location");
            assert_eq!(dialogs[0][2], "ERROR");
            assert_eq!(rig.frames.statuses(), ["done"], "{path}");
            assert_eq!(rig.shell.names(), Vec::<String>::new(), "{path}");
        }
    }

    #[test]
    fn import_in_process_refuses_before_the_engine_is_installed() {
        // `engine_dispatch::install` needs an `AppHandle`, so no test installs the context.
        let rig = Rig::new();
        let request = rig.request(Runner::Gog, "g1");
        assert_eq!(
            tauri::async_runtime::block_on(import_in_process(request)),
            Err(NOT_READY.to_string())
        );
    }

    #[test]
    fn a_gog_import_runs_the_op_queues_the_redist_and_adds_the_shortcuts() {
        let rig = Rig::new();
        let element = json!({ "params": { "appName": "gog-redist" } });
        *rig.shell.store_reply.lock().unwrap() =
            Ok(json!({ "stdout": "", "stderr": "", "redistQueue": element }));
        let request = rig.request(Runner::Gog, "g1");
        let path = request.path.clone();

        assert_eq!(rig.run(request), Ok(Imported::Done));

        assert_eq!(rig.shell.called("gog_import"), [json!(["g1", path])]);
        assert_eq!(rig.shell.called("enqueue"), [element]);
        assert_eq!(rig.shell.called("shortcuts"), [json!(["gog", "g1"])]);
        assert_eq!(
            rig.shell.called("notify"),
            [json!(["Test Game", "Game Imported"])]
        );
        assert_eq!(rig.frames.statuses(), ["importing", "done"]);
        assert_eq!(rig.frames.on("showDialog"), Vec::<Vec<Value>>::new());
        assert_eq!(
            *rig.shell.held_during_store_op.lock().unwrap(),
            [REGISTRANT]
        );
        assert!(rig.shell.shutdown.drain(Duration::ZERO).is_empty());
    }

    fn wine_request(rig: &Rig, app_name: &str, bottle: Option<&str>) -> ImportRequest {
        let mut request = rig.request(Runner::Gog, app_name);
        request.wine_prefix = Some("/prefixes/own".to_string());
        request.wine_version = Some(wine());
        request.wine_crossover_bottle = bottle.map(str::to_string);
        request
    }

    fn wine() -> Value {
        json!({ "bin": "/wine/bin/wine64", "name": "Test Wine", "type": "wine" })
    }

    impl Rig {
        fn game_file(&self, app_name: &str) -> std::path::PathBuf {
            self.home
                .root()
                .join("GamesConfig")
                .join(format!("{app_name}.json"))
        }

        /// The game's entry of its settings file on disk.
        fn stored(&self, app_name: &str) -> Value {
            let text = fs::read_to_string(self.game_file(app_name)).expect("a settings file");
            serde_json::from_str::<Value>(&text).unwrap()[app_name].clone()
        }
    }

    #[test]
    fn a_wine_choice_writes_exactly_the_keys_that_were_sent() {
        for (bottle, expected) in [
            (
                None,
                json!({ "winePrefix": "/prefixes/own", "wineVersion": wine() }),
            ),
            (
                Some("Shared"),
                json!({
                    "winePrefix": "/prefixes/own",
                    "wineVersion": wine(),
                    "wineCrossoverBottle": "Shared",
                }),
            ),
        ] {
            let rig = Rig::new();
            assert_eq!(
                rig.run(wine_request(&rig, "g1", bottle)),
                Ok(Imported::Done)
            );
            assert_eq!(rig.stored("g1"), expected, "{bottle:?}");
        }
    }

    #[test]
    fn an_engine_choice_writes_exactly_the_keys_of_import_engine_settings() {
        let rig = Rig::new();
        let mut request = wine_request(&rig, "g1", Some("Sent"));
        request.engine_override = Some("automatic".to_string());
        let expected =
            import_engine_settings(&json!("gog"), &json!("g1"), &json!("automatic")).unwrap();
        // The override and the bottle computed from the game, never the sent bottle or the Wine choice.
        assert_eq!(expected.as_object().unwrap().len(), 2);

        assert_eq!(rig.run(request), Ok(Imported::Done));

        assert_eq!(rig.stored("g1"), expected);
    }

    #[test]
    fn an_import_with_no_choice_writes_no_settings_file() {
        let rig = Rig::new();
        let mut request = rig.request(Runner::Gog, "g1");
        request.engine_override = Some("legacy:x".to_string());
        request.wine_prefix = Some("/prefixes/own".to_string());
        assert_eq!(rig.run(request), Ok(Imported::Done));
        assert!(!rig.game_file("g1").exists());
    }

    #[test]
    fn the_write_keeps_what_was_stored_and_the_settings_read_sees_it() {
        let rig = Rig::new();
        fs::create_dir_all(rig.home.root().join("GamesConfig")).unwrap();
        fs::write(
            rig.game_file("g1"),
            json!({ "g1": { "language": "de" }, "version": "v0" }).to_string(),
        )
        .unwrap();
        // Read first, so the store holds the document before the import writes it.
        let before = read_stored_game_config(&rig.engine, "g1").unwrap();
        assert_eq!(Value::Object(before), json!({ "language": "de" }));

        assert_eq!(rig.run(wine_request(&rig, "g1", None)), Ok(Imported::Done));

        let expected = json!({
            "language": "de",
            "winePrefix": "/prefixes/own",
            "wineVersion": wine(),
        });
        let after = read_stored_game_config(&rig.engine, "g1").unwrap();
        assert_eq!(Value::Object(after), expected);
        assert_eq!(rig.stored("g1"), expected);
    }

    #[test]
    fn a_failed_write_keeps_the_game_imported_shows_the_dialog_and_answers_error() {
        let rig = Rig::new();
        // A file where the settings folder belongs: no settings file can be written, on any host or as any user.
        fs::write(rig.home.root().join("GamesConfig"), b"not a folder").unwrap();

        assert_eq!(rig.run(wine_request(&rig, "g1", None)), Ok(Imported::Error));

        assert_eq!(rig.shell.called("gog_import").len(), 1);
        let dialogs = rig.frames.on("showDialog");
        assert_eq!(dialogs.len(), 1);
        assert_eq!(dialogs[0][0], "Settings not saved");
        assert!(dialogs[0][1]
            .as_str()
            .unwrap()
            .starts_with("GameLib imported Test Game, but couldn't save"));
        assert_eq!(dialogs[0][2], "ERROR");
        assert_eq!(
            rig.shell.called("notify"),
            [json!(["Test Game", "Game Imported"])]
        );
        assert_eq!(rig.frames.statuses(), ["importing", "done"]);
    }

    #[cfg(unix)]
    #[test]
    fn a_read_only_settings_folder_fails_the_write_and_answers_error() {
        use std::os::unix::fs::PermissionsExt;
        let rig = Rig::new();
        let folder = rig.home.root().join("GamesConfig");
        fs::create_dir_all(&folder).unwrap();
        fs::set_permissions(&folder, fs::Permissions::from_mode(0o500)).unwrap();

        let answer = rig.run(wine_request(&rig, "g1", None));

        // Restored first, so a failed assertion still leaves a folder the fixture can remove.
        fs::set_permissions(&folder, fs::Permissions::from_mode(0o700)).unwrap();
        assert_eq!(answer, Ok(Imported::Error));
        assert!(!rig.game_file("g1").exists());
        assert_eq!(rig.frames.on("showDialog")[0][0], "Settings not saved");
        assert_eq!(rig.frames.statuses(), ["importing", "done"]);
    }

    #[test]
    fn a_store_run_that_never_answers_notifies_the_failure() {
        let rig = Rig::new();
        *rig.shell.store_reply.lock().unwrap() = Err("nile_import:failed".to_string());
        assert_eq!(
            rig.run(rig.request(Runner::Nile, "untitled")),
            Ok(Imported::Error)
        );
        assert_eq!(
            rig.shell.called("notify"),
            [json!(["untitled", "Importing Failed"])]
        );
        assert_eq!(rig.shell.called("shortcuts"), Vec::<Value>::new());
        assert_eq!(rig.frames.statuses(), ["importing", "done"]);
    }

    #[test]
    fn a_legendary_import_stops_when_epic_is_down() {
        let rig = Rig::new();
        *rig.shell.epic.lock().unwrap() = json!(true);
        assert_eq!(
            rig.run(rig.request(Runner::Legendary, "l1")),
            Ok(Imported::Error)
        );
        assert_eq!(rig.shell.names(), ["epic"]);
        assert_eq!(rig.frames.on("showDialog")[0][0], "Warning");
        assert_eq!(rig.frames.statuses(), Vec::<String>::new());
    }

    #[test]
    fn no_import_starts_once_exit_has_begun() {
        let rig = Rig::new();
        rig.shell.shutdown.token().cancel();
        assert_eq!(
            rig.run(rig.request(Runner::Gog, "g1")),
            Err(SHUTTING_DOWN.to_string())
        );
        assert_eq!(rig.shell.names(), Vec::<String>::new());
        assert_eq!(rig.frames.statuses(), Vec::<String>::new());
    }
}
