//! The renderer's shortcut channels answered by the shell (98.1-15, ROADMAP 98.1 SC3): what the TypeScript
//! resolvers assembled before they called Rust (the game, the shortcut settings and the two GOG lookups),
//! assembled here, then the `shortcuts_*` op body called in process.
//!
//! Every read and every op goes through [`ShortcutReads`], so the golden replay (98.1-03) scripts the ops the
//! TypeScript oracle scripted and runs the real settings merge and file checks over a temp profile.
//! [`ProdShortcutReads`] reads the runners' Rust libraries and the installed engine context. The op bodies and
//! the GOG lookups drive their crates' own runtimes, so each runs on a plain thread holding a `Shutdown`
//! registrant for as long as it is in flight.
//!
//! The input is built from the stored library entry; the renderer supplies the app name and the runner and
//! nothing else (T-98.1-35). Nothing here formats an app name, a title or a path into a log line or an error
//! (T-98.1-37).

use super::*;

use std::future::Future;
use std::path::Path;
use std::pin::Pin;

use crate::game_native::{parse_get_game_info, ProdReads, RunnerReads};
use crate::native_router::{invalid_args, on_plain_thread, NativeCtx, NativeFuture};
use crate::settings_native::settings_barrier;

use gamelib_app::game::HostOs;
use gamelib_shortcuts::game::{ShortcutGame, ShortcutSettings};
use serde_json::{json, Map, Value};

/// What a read or an op resolves, over a `'static` future.
pub(crate) type ReadFuture<T> = Pin<Box<dyn Future<Output = T> + Send + 'static>>;

/// A refused renderer argument: the zod path and code the sidecar's tuple answered, never the value.
type Rejection = (&'static str, &'static str);

/// What an op answers when the engine context is not installed yet.
const SETTINGS_NOT_READY: &str = "shortcuts:not-ready";

/// What an op answers when its inputs cannot be encoded.
const SETTINGS_UNREADABLE: &str = "shortcuts:bad-settings";

/// The logged line of a GOG executable lookup that failed.
const EXECUTABLE_LOOKUP_FAILED: &str = "shortcuts: the GOG executable lookup failed";

/// The logged line of a GOG product icon lookup that failed.
const ICON_LOOKUP_FAILED: &str = "shortcuts: the GOG product icon lookup failed";

/// Which op the inputs are for: what it needs decides whether a GOG icon or store executable is looked up.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ShortcutOp {
    Add,
    Remove,
    SteamAdd,
    SteamCheck,
}

/// The `shortcuts_*` op a channel ends in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum CrateOp {
    Exists,
    Add,
    Remove,
    SteamAdd,
    SteamRemove,
    SteamIsAdded,
}

impl CrateOp {
    /// The op's wire name, which the goldens record.
    #[cfg(test)]
    pub(crate) fn name(self) -> &'static str {
        match self {
            CrateOp::Exists => "shortcuts_exist",
            CrateOp::Add => "shortcuts_add",
            CrateOp::Remove => "shortcuts_remove",
            CrateOp::SteamAdd => "shortcuts_steam_add",
            CrateOp::SteamRemove => "shortcuts_steam_remove",
            CrateOp::SteamIsAdded => "shortcuts_steam_is_added",
        }
    }
}

/// What the shortcut channels reach outside their own arguments.
pub(crate) trait ShortcutReads: Send + Sync {
    /// The host the inputs are gathered for.
    fn host_os(&self) -> HostOs;
    /// The runner's library entry for the title, `None` for one it lacks.
    fn library_entry(
        &self,
        runner: &'static str,
        app_name: &str,
    ) -> ReadFuture<Result<Option<Value>, String>>;
    /// The global settings over the factory defaults.
    fn global_settings(&self) -> ReadFuture<Result<Map<String, Value>, String>>;
    /// Whether a file of the install exists.
    fn file_exists(&self, path: &Path) -> bool;
    /// GOG only: the `gog_executable` op, the primary play task's path.
    fn gog_executable(&self, app_name: &str) -> ReadFuture<Result<Value, String>>;
    /// GOG only: the `gog_product_api` op's `{ status, data }`, or `null` for a title GOG has nothing for.
    fn gog_product_api(&self, app_name: &str) -> ReadFuture<Result<Value, String>>;
    /// One shortcut op over its one object argument.
    fn call(&self, op: CrateOp, request: Value) -> ReadFuture<Result<Value, String>>;
    /// Writes one fixed line to the log.
    fn log(&self, line: &'static str);
}

/// The inputs of one op for one title, the port of the TypeScript `shortcutInputs`. A title no library holds has an
/// empty title (the op refuses to add or remove one, and answers `false` for a check) and no art or install. The GOG
/// lookups are lazy: the store executable only for the Windows shortcut icon, the product icon only for an op that
/// draws an icon and only when the install ships none. A lookup that fails is logged and left out; it never fails
/// the op.
pub(crate) async fn shortcut_inputs(
    reads: &dyn ShortcutReads,
    runner: &'static str,
    app_name: &str,
    op: ShortcutOp,
) -> Result<(ShortcutGame, ShortcutSettings), String> {
    let entry = reads
        .library_entry(runner, app_name)
        .await?
        .unwrap_or_default();
    let merged = reads.global_settings().await?;
    let settings: ShortcutSettings =
        serde_json::from_value(crate::sideload_dispatch::shortcut_settings(&merged))
            .map_err(|_| SETTINGS_UNREADABLE.to_string())?;

    let text = |value: &Value| value.as_str().map(str::to_string);
    let install = &entry["install"];
    let mut game = ShortcutGame {
        app_name: app_name.to_string(),
        runner: runner.to_string(),
        title: text(&entry["title"]).unwrap_or_default(),
        is_dlc: install["is_dlc"] == Value::Bool(true),
        art_square: text(&entry["art_square"]),
        art_cover: text(&entry["art_cover"]),
        art_logo: text(&entry["art_logo"]),
        install_path: text(&install["install_path"]),
        executable: text(&install["executable"]),
        // `storeCapabilities[runner].canAddSteamShortcut`: a Steam title is already in Steam.
        can_add_steam_shortcut: runner != "steam",
        gog_executable: None,
        gog_product_icon: None,
    };

    let host = reads.host_os();
    let is_gog = runner == "gog";
    let draws_icon = match op {
        ShortcutOp::SteamAdd => true,
        ShortcutOp::Add => {
            host != HostOs::Windows || (settings.add_steam_shortcuts && game.can_add_steam_shortcut)
        }
        ShortcutOp::Remove | ShortcutOp::SteamCheck => false,
    };
    if is_gog && op == ShortcutOp::Add && host == HostOs::Windows {
        match reads.gog_executable(app_name).await {
            Ok(Value::String(path)) => game.gog_executable = Some(path),
            _ => reads.log(EXECUTABLE_LOOKUP_FAILED),
        }
    }
    if is_gog && draws_icon && !ships_an_icon(reads, game.install_path.as_deref(), app_name) {
        match reads
            .gog_product_api(app_name)
            .await
            .and_then(|answer| product_icon(&answer))
        {
            Ok(icon) => game.gog_product_icon = icon,
            Err(_) => reads.log(ICON_LOOKUP_FAILED),
        }
    }
    Ok((game, settings))
}

/// Whether the install holds one of the two icon files the crate prefers over GOG's product icon.
fn ships_an_icon(reads: &dyn ShortcutReads, install_path: Option<&str>, app_name: &str) -> bool {
    let Some(install_path) = install_path.filter(|path| !path.is_empty()) else {
        return false;
    };
    let folder = Path::new(install_path);
    reads.file_exists(&folder.join(format!("goggame-{app_name}.ico")))
        || reads.file_exists(&folder.join("support").join("icon.png"))
}

/// `data.images.icon` of a product API answer. `null` is GOG having nothing for the title; an answer that is not
/// `{ status, data }` is a failed lookup.
fn product_icon(answer: &Value) -> Result<Option<String>, String> {
    if answer.is_null() {
        return Ok(None);
    }
    if !answer["status"].is_number() || !answer["data"].is_object() {
        return Err(ICON_LOOKUP_FAILED.to_string());
    }
    Ok(answer["data"]["images"]["icon"]
        .as_str()
        .map(str::to_string))
}

/// Decodes `[appName, runner, fromMenu?]`.
fn parse_add(args: &[Value]) -> Result<(String, &'static str, Option<bool>), Rejection> {
    if args.len() > 3 {
        return Err(("(args)", "too_big"));
    }
    let (app_name, runner) = parse_get_game_info(&args[..args.len().min(2)])?;
    let from_menu = match args.get(2) {
        None | Some(Value::Null) => None,
        Some(Value::Bool(from_menu)) => Some(*from_menu),
        Some(_) => return Err(("2", "invalid_type")),
    };
    Ok((app_name, runner, from_menu))
}

/// An add or remove outcome's disk re-check: whether a shortcut GameLib wrote is on disk once the op has settled.
fn exists_after(outcome: &Value) -> Value {
    Value::Bool(outcome["existsAfter"] == Value::Bool(true))
}

/// An input as the JSON the op decodes.
fn as_json<T: serde::Serialize>(input: &T) -> Result<Value, String> {
    serde_json::to_value(input).map_err(|_| SETTINGS_UNREADABLE.to_string())
}

/// `addShortcut` over its reads: Rust writes the files and raises the result notification.
async fn add_shortcut_with(reads: &dyn ShortcutReads, args: &[Value]) -> Result<Value, String> {
    let (app_name, runner, from_menu) =
        parse_add(args).map_err(|(path, code)| invalid_args("addShortcut", &[path], &[code]))?;
    let (game, settings) = shortcut_inputs(reads, runner, &app_name, ShortcutOp::Add).await?;
    let mut request = json!({
        "game": as_json(&game)?,
        "settings": as_json(&settings)?,
        "notify": true,
    });
    if let Some(from_menu) = from_menu {
        request["fromMenu"] = Value::Bool(from_menu);
    }
    let outcome = reads.call(CrateOp::Add, request).await?;
    Ok(exists_after(&outcome))
}

/// Decodes `[appName, runner]` for `channel`.
fn parse_game(channel: &str, args: &[Value]) -> Result<(String, &'static str), String> {
    parse_get_game_info(args).map_err(|(path, code)| invalid_args(channel, &[path], &[code]))
}

/// `shortcutsExists` over its reads. Only the title is read: a title the library holds none for is not sent, and
/// the op answers `false` without building a path from a made-up name.
async fn shortcuts_exists_with(reads: &dyn ShortcutReads, args: &[Value]) -> Result<Value, String> {
    let (app_name, runner) = parse_game("shortcutsExists", args)?;
    let entry = reads
        .library_entry(runner, &app_name)
        .await?
        .unwrap_or_default();
    let mut request = json!({ "appName": app_name, "runner": runner });
    if let Some(title) = entry["title"].as_str() {
        request["title"] = json!(title);
    }
    reads.call(CrateOp::Exists, request).await
}

/// `removeShortcut` over its reads: Rust removes the files it can prove it wrote and raises the result notification.
async fn remove_shortcut_with(reads: &dyn ShortcutReads, args: &[Value]) -> Result<Value, String> {
    let (app_name, runner) = parse_game("removeShortcut", args)?;
    let (game, _) = shortcut_inputs(reads, runner, &app_name, ShortcutOp::Remove).await?;
    let request = json!({ "game": as_json(&game)?, "notify": true });
    let outcome = reads.call(CrateOp::Remove, request).await?;
    Ok(exists_after(&outcome))
}

/// One of the three Steam channels: the game and the settings, then its op.
async fn steam_op_with(
    reads: &dyn ShortcutReads,
    channel: &str,
    args: &[Value],
    op: ShortcutOp,
    crate_op: CrateOp,
) -> Result<Value, String> {
    let (app_name, runner) = parse_game(channel, args)?;
    let (game, settings) = shortcut_inputs(reads, runner, &app_name, op).await?;
    let request = json!({ "game": as_json(&game)?, "settings": as_json(&settings)? });
    reads.call(crate_op, request).await
}

/// `addToSteam` over its reads: whether the game was added to Steam as a non-Steam shortcut.
async fn add_to_steam_with(reads: &dyn ShortcutReads, args: &[Value]) -> Result<Value, String> {
    let answer = steam_op_with(
        reads,
        "addToSteam",
        args,
        ShortcutOp::SteamAdd,
        CrateOp::SteamAdd,
    )
    .await?;
    Ok(Value::Bool(answer == Value::Bool(true)))
}

/// `removeFromSteam` over its reads: whether the game is gone from Steam. `false` when an entry is still there
/// or a file could not be read or written.
async fn remove_from_steam_with(
    reads: &dyn ShortcutReads,
    args: &[Value],
) -> Result<Value, String> {
    let answer = steam_op_with(
        reads,
        "removeFromSteam",
        args,
        ShortcutOp::SteamCheck,
        CrateOp::SteamRemove,
    )
    .await?;
    Ok(Value::Bool(answer == Value::Bool(true)))
}

/// `isAddedToSteam` over its reads: whether the game is already a non-Steam shortcut in Steam.
async fn is_added_to_steam_with(
    reads: &dyn ShortcutReads,
    args: &[Value],
) -> Result<Value, String> {
    let answer = steam_op_with(
        reads,
        "isAddedToSteam",
        args,
        ShortcutOp::SteamCheck,
        CrateOp::SteamIsAdded,
    )
    .await?;
    Ok(Value::Bool(answer == Value::Bool(true)))
}

/// `shortcutsExists` (invoke, slice `shortcuts`). It reads no setting, so it waits for no write.
pub(crate) fn shortcuts_exists(_ctx: Arc<NativeCtx>, args: Vec<Value>) -> NativeFuture {
    Box::pin(async move { shortcuts_exists_with(&ProdShortcutReads, &args).await })
}

/// `removeShortcut` (invoke, slice `shortcuts`). It reads the settings after every write sent before it, as do the
/// handlers below.
pub(crate) fn remove_shortcut(ctx: Arc<NativeCtx>, args: Vec<Value>) -> NativeFuture {
    Box::pin(async move {
        settings_barrier(&ctx).await?;
        remove_shortcut_with(&ProdShortcutReads, &args).await
    })
}

/// `addToSteam` (invoke, slice `shortcuts`).
pub(crate) fn add_to_steam(ctx: Arc<NativeCtx>, args: Vec<Value>) -> NativeFuture {
    Box::pin(async move {
        settings_barrier(&ctx).await?;
        add_to_steam_with(&ProdShortcutReads, &args).await
    })
}

/// `removeFromSteam` (invoke, slice `shortcuts`).
pub(crate) fn remove_from_steam(ctx: Arc<NativeCtx>, args: Vec<Value>) -> NativeFuture {
    Box::pin(async move {
        settings_barrier(&ctx).await?;
        remove_from_steam_with(&ProdShortcutReads, &args).await
    })
}

/// `isAddedToSteam` (invoke, slice `shortcuts`).
pub(crate) fn is_added_to_steam(ctx: Arc<NativeCtx>, args: Vec<Value>) -> NativeFuture {
    Box::pin(async move {
        settings_barrier(&ctx).await?;
        is_added_to_steam_with(&ProdShortcutReads, &args).await
    })
}

/// `addShortcut` (invoke, slice `shortcuts`).
pub(crate) fn add_shortcut(ctx: Arc<NativeCtx>, args: Vec<Value>) -> NativeFuture {
    Box::pin(async move {
        settings_barrier(&ctx).await?;
        add_shortcut_with(&ProdShortcutReads, &args).await
    })
}

// ---------------------------------------------------------------------------------------------
// The real reads
// ---------------------------------------------------------------------------------------------

/// Runs `work` on a plain thread (the op bodies refuse a tokio context), holding a `Shutdown` registrant for
/// exactly as long as it is in flight. The crates keep their own request timeouts.
fn on_thread<T: Send + 'static>(
    name: &'static str,
    work: impl FnOnce() -> Result<T, String> + Send + 'static,
) -> ReadFuture<Result<T, String>> {
    Box::pin(async move {
        let registrant = gamelib_core::shutdown::global().register(name);
        let answer = on_plain_thread(name, work).await;
        drop(registrant);
        answer?
    })
}

/// The real libraries, the installed engine context and the shell's op bodies.
struct ProdShortcutReads;

impl ShortcutReads for ProdShortcutReads {
    fn host_os(&self) -> HostOs {
        HostOs::current()
    }

    fn library_entry(
        &self,
        runner: &'static str,
        app_name: &str,
    ) -> ReadFuture<Result<Option<Value>, String>> {
        ProdReads.library_entry(runner, app_name)
    }

    fn global_settings(&self) -> ReadFuture<Result<Map<String, Value>, String>> {
        on_thread("shortcuts-settings", || {
            let engine = crate::engine_dispatch::engine_ctx()
                .ok_or_else(|| SETTINGS_NOT_READY.to_string())?;
            Ok(gamelib_engine::config::global_settings_merged(
                engine,
                &crate::settings_native::boot_facts(),
            ))
        })
    }

    fn file_exists(&self, path: &Path) -> bool {
        path.exists()
    }

    fn gog_executable(&self, app_name: &str) -> ReadFuture<Result<Value, String>> {
        let args = vec![json!(app_name)];
        on_thread("gog_executable", move || {
            crate::gog_dispatch::rpc_gog_op("gog_executable", &args)
        })
    }

    fn gog_product_api(&self, app_name: &str) -> ReadFuture<Result<Value, String>> {
        let args = vec![json!(app_name), json!([])];
        on_thread("gog_product_api", move || {
            crate::gog_dispatch::rpc_gog_op("gog_product_api", &args)
        })
    }

    fn call(&self, op: CrateOp, request: Value) -> ReadFuture<Result<Value, String>> {
        on_thread("shortcuts-op", move || {
            use crate::shortcuts_dispatch as dispatch;
            let args = [request];
            match op {
                CrateOp::Exists => dispatch::rpc_shortcuts_exist(&args),
                CrateOp::Add => dispatch::rpc_shortcuts_add(&args),
                CrateOp::Remove => dispatch::rpc_shortcuts_remove(&args),
                CrateOp::SteamAdd => dispatch::rpc_shortcuts_steam_add(&args),
                CrateOp::SteamRemove => dispatch::rpc_shortcuts_steam_remove(&args),
                CrateOp::SteamIsAdded => dispatch::rpc_shortcuts_steam_is_added(&args),
            }
        })
    }

    fn log(&self, line: &'static str) {
        shell_log(line);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gamelib_core::shutdown::Shutdown;
    use gamelib_engine::config::{global_settings_merged, SettingsFacts};
    use gamelib_engine::ctx::{EngineCtx, EnginePaths, Platform};
    use gamelib_store::host::StoreHost;
    use gamelib_testutil::FakeHome;
    use std::collections::BTreeMap;
    use std::path::PathBuf;
    use std::sync::Mutex;
    use std::time::SystemTime;

    // ── The golden loader ────────────────────────────────────────────────────────────────────────────

    fn family_dir() -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("crates/gamelib-app/tests/fixtures/golden/shortcuts")
    }

    fn read_json(path: &Path) -> Value {
        serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
    }

    fn manifest() -> Value {
        read_json(&family_dir().join("MANIFEST.json"))
    }

    /// Every golden of `channel` as `(id, json)`, exactly as many as the manifest records.
    fn goldens(channel: &str) -> Vec<(String, Value)> {
        let mut cases: Vec<(String, Value)> = std::fs::read_dir(family_dir().join(channel))
            .unwrap()
            .map(|entry| entry.unwrap().path())
            .filter(|path| path.extension().is_some_and(|ext| ext == "json"))
            .map(|path| {
                let id = path.file_stem().unwrap().to_string_lossy().into_owned();
                (id, read_json(&path))
            })
            .collect();
        cases.sort_by(|a, b| a.0.cmp(&b.0));
        let recorded = manifest()["channels"][channel].as_u64().unwrap();
        assert!(recorded > 0, "{channel}: no golden recorded");
        assert_eq!(cases.len() as u64, recorded, "{channel}: golden count");
        cases
    }

    /// `value` with every string (and key) rewritten.
    fn map_strings(value: &Value, map: &dyn Fn(&str) -> String) -> Value {
        match value {
            Value::String(text) => Value::String(map(text)),
            Value::Array(items) => {
                Value::Array(items.iter().map(|v| map_strings(v, map)).collect())
            }
            Value::Object(object) => Value::Object(
                object
                    .iter()
                    .map(|(k, v)| (map(k), map_strings(v, map)))
                    .collect(),
            ),
            other => other.clone(),
        }
    }

    // ── The scripted world ───────────────────────────────────────────────────────────────────────────

    /// One golden's profile on disk and its scripted ops, over the real settings merge and file checks.
    struct World {
        home: FakeHome,
        scenario: Value,
        engine: EngineCtx,
        facts: SettingsFacts,
        host: HostOs,
        calls: Mutex<Vec<Value>>,
        logs: Mutex<Vec<&'static str>>,
    }

    impl World {
        fn new(golden: &Value) -> World {
            let manifest = manifest();
            let home = FakeHome::new("gamelib-shortcuts-native-");
            let root = home.root().to_string_lossy().into_owned();
            let with_root = |text: &str| text.replace("{root}", &root);
            let scenario = map_strings(&golden["scenario"], &with_root);

            let app_folder = home.root().join("appData").join("GameLib");
            std::fs::create_dir_all(&app_folder).unwrap();
            let mut global = map_strings(&manifest["baseGlobal"], &with_root)
                .as_object()
                .unwrap()
                .clone();
            for (key, value) in scenario["global"].as_object().into_iter().flatten() {
                // A `null` removes the base key.
                if value.is_null() {
                    global.remove(key);
                } else {
                    global.insert(key.clone(), value.clone());
                }
            }
            std::fs::write(
                app_folder.join("config.json"),
                json!({ "defaultSettings": global, "version": "v0" }).to_string(),
            )
            .unwrap();
            for entry in scenario["tree"].as_array().into_iter().flatten() {
                let path = PathBuf::from(entry["path"].as_str().unwrap());
                if entry["type"] == "dir" {
                    std::fs::create_dir_all(path).unwrap();
                } else {
                    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
                    std::fs::write(path, "x").unwrap();
                }
            }

            let host = HostOs::from_word(golden["host"].as_str().unwrap()).unwrap();
            let platform = match host {
                HostOs::Mac => Platform::Mac,
                HostOs::Linux => Platform::Linux,
                HostOs::Windows => Platform::Windows,
            };
            let engine = EngineCtx::new(
                Arc::new(StoreHost::new()),
                Arc::new(gamelib_core::clock::SystemClock),
                platform,
                EnginePaths {
                    app_folder: app_folder.clone(),
                    user_data: app_folder.clone(),
                    tools_path: app_folder.join("tools"),
                    user_home: home.root().join("home"),
                    temp: home.root().join("temp"),
                },
                Shutdown::new(),
            );
            let facts = SettingsFacts {
                is_flatpak: false,
                steam_root_default: Some(with_root("{root}/steam-root")),
                program_files_x86: None,
            };
            World {
                home,
                scenario,
                engine,
                facts,
                host,
                calls: Mutex::new(Vec::new()),
                logs: Mutex::new(Vec::new()),
            }
        }

        /// The golden's scripted answer for `op`, recorded as an effect.
        fn scripted(&self, op: &str, args: Value) -> ReadFuture<Result<Value, String>> {
            self.calls
                .lock()
                .unwrap()
                .push(json!({ "rust": op, "args": args }));
            let script = &self.scenario["rust"][op];
            let answer = match script["error"].as_str() {
                Some(error) => Err(error.to_string()),
                None => Ok(script
                    .as_object()
                    .and_then(|script| script.get("answer"))
                    .unwrap_or_else(|| panic!("unscripted op {op}"))
                    .clone()),
            };
            Box::pin(async move { answer })
        }

        /// The recorded calls with the temp root back as `{root}`, forward slashes.
        fn effects(&self) -> Vec<Value> {
            let root = self.home.root().to_string_lossy().into_owned();
            let token = |text: &str| {
                let out = text.replace(&root, "{root}");
                if out == text {
                    out
                } else {
                    out.replace('\\', "/")
                }
            };
            self.calls
                .lock()
                .unwrap()
                .iter()
                .map(|call| map_strings(call, &token))
                .collect()
        }
    }

    impl ShortcutReads for World {
        fn host_os(&self) -> HostOs {
            self.host
        }

        fn library_entry(
            &self,
            runner: &'static str,
            app_name: &str,
        ) -> ReadFuture<Result<Option<Value>, String>> {
            let library = if runner == "steam" {
                &self.scenario["steam"]["library"]
            } else {
                &self.scenario[runner]
            };
            let entry = library
                .as_array()
                .into_iter()
                .flatten()
                .find(|entry| entry["app_name"] == app_name)
                .cloned();
            Box::pin(async move { Ok(entry) })
        }

        fn global_settings(&self) -> ReadFuture<Result<Map<String, Value>, String>> {
            let merged = global_settings_merged(&self.engine, &self.facts);
            Box::pin(async move { Ok(merged) })
        }

        fn file_exists(&self, path: &Path) -> bool {
            path.exists()
        }

        fn gog_executable(&self, app_name: &str) -> ReadFuture<Result<Value, String>> {
            self.scripted("gog_executable", json!([app_name]))
        }

        fn gog_product_api(&self, app_name: &str) -> ReadFuture<Result<Value, String>> {
            self.scripted("gog_product_api", json!([app_name, []]))
        }

        fn call(&self, op: CrateOp, request: Value) -> ReadFuture<Result<Value, String>> {
            self.scripted(op.name(), json!([request]))
        }

        fn log(&self, line: &'static str) {
            self.logs.lock().unwrap().push(line);
        }
    }

    // ── The replay ───────────────────────────────────────────────────────────────────────────────────

    /// The one deliberate difference from the recordings (98.1-03, `deferred-items.md`). For a title no library holds, the
    /// TypeScript described the game from its `getGameInfo` sentinel (`appName: ''`, or no `appName` and no `runner` at all),
    /// which the op refused as bad args. Rust builds it from the renderer's app name and runner: the two are filled in,
    /// `canAddSteamShortcut` follows the runner, the sentinel's empty art and (for `shortcutsExists`) empty title are
    /// absent, and the GOG lookups name the title.
    fn built_from_the_renderer(effects: &mut [Value], app_name: &str, runner: &str) {
        for effect in effects {
            let lookup = effect["rust"] == "gog_executable" || effect["rust"] == "gog_product_api";
            let exists = effect["rust"] == "shortcuts_exist";
            if lookup {
                assert_eq!(effect["args"][0], "", "the sentinel names no title");
                effect["args"][0] = json!(app_name);
            } else if exists {
                let request = effect["args"][0].as_object_mut().unwrap();
                if request.get("title") == Some(&json!("")) {
                    request.remove("title");
                }
            } else {
                let game = effect["args"][0]["game"].as_object_mut().unwrap();
                assert!(
                    game.get("appName")
                        .and_then(Value::as_str)
                        .unwrap_or("")
                        .is_empty(),
                    "the sentinel names no title"
                );
                game.insert("appName".to_string(), json!(app_name));
                game.insert("runner".to_string(), json!(runner));
                game.insert("canAddSteamShortcut".to_string(), json!(runner != "steam"));
                for art in ["artSquare", "artCover"] {
                    if game.get(art) == Some(&json!("")) {
                        game.remove(art);
                    }
                }
            }
        }
    }

    /// The fixed lines the golden's GOG warnings map to.
    fn expected_lines(golden: &Value) -> Vec<&'static str> {
        golden["logs"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|line| match line["category"].as_str().unwrap() {
                "gog-executable-lookup-failed" => Some(EXECUTABLE_LOOKUP_FAILED),
                "gog-product-icon-lookup-failed" => Some(ICON_LOOKUP_FAILED),
                _ => None,
            })
            .collect()
    }

    fn reply_of(golden: &Value) -> Result<Value, String> {
        let reply = golden["reply"].as_object().unwrap();
        if let Some(message) = reply.get("threw") {
            return Err(message.as_str().unwrap().to_string());
        }
        Ok(reply.get("value").cloned().unwrap_or(Value::Null))
    }

    /// Replays every golden of `channel` through `serve`, holding each to its reply, its Rust calls and its log lines.
    fn replay<F>(channel: &str, serve: F)
    where
        F: for<'a> Fn(
            &'a World,
            &'a [Value],
        ) -> Pin<Box<dyn Future<Output = Result<Value, String>> + 'a>>,
    {
        replay_expecting(channel, reply_of, serve);
    }

    /// [`replay`] with the reply each golden is held to given by `expected_reply`.
    fn replay_expecting<F>(
        channel: &str,
        expected_reply: fn(&Value) -> Result<Value, String>,
        serve: F,
    ) where
        F: for<'a> Fn(
            &'a World,
            &'a [Value],
        ) -> Pin<Box<dyn Future<Output = Result<Value, String>> + 'a>>,
    {
        for (id, golden) in goldens(channel) {
            let world = World::new(&golden);
            let args = golden["args"].as_array().unwrap().clone();
            let reply = tauri::async_runtime::block_on(serve(&world, &args));

            let mut expected = golden["effects"].as_array().unwrap().clone();
            if id.ends_with("-absent") {
                built_from_the_renderer(
                    &mut expected,
                    args[0].as_str().unwrap(),
                    args[1].as_str().unwrap(),
                );
            }
            assert_eq!(world.effects(), expected, "{channel}/{id}");
            assert_eq!(reply, expected_reply(&golden), "{channel}/{id}");
            assert_eq!(
                *world.logs.lock().unwrap(),
                expected_lines(&golden),
                "{channel}/{id}"
            );
        }
    }

    #[test]
    fn every_add_shortcut_golden_replays() {
        replay("addShortcut", |world, args| {
            Box::pin(add_shortcut_with(world, args))
        });
    }

    /// The two lines name no title: a lookup failure is logged without the app name (T-98.1-37).
    #[test]
    fn a_failed_gog_lookup_is_logged_as_a_fixed_line_and_the_add_goes_without_the_field() {
        let (_, golden) = goldens("addShortcut")
            .into_iter()
            .find(|(id, _)| id == "gog-win32-both-lookups-fail")
            .unwrap();
        let world = World::new(&golden);
        let args = golden["args"].as_array().unwrap().clone();
        let reply = tauri::async_runtime::block_on(add_shortcut_with(&world, &args));
        assert_eq!(reply, Ok(json!(true)));
        let effects = world.effects();
        let game = &effects.last().unwrap()["args"][0]["game"];
        assert!(game.get("gogExecutable").is_none() && game.get("gogProductIcon").is_none());
        let lines = world.logs.lock().unwrap();
        assert_eq!(*lines, [EXECUTABLE_LOOKUP_FAILED, ICON_LOOKUP_FAILED]);
        assert!(lines.iter().all(|line| !line.contains("1207658930")));
    }

    #[test]
    fn every_shortcuts_exists_golden_replays() {
        replay("shortcutsExists", |world, args| {
            Box::pin(shortcuts_exists_with(world, args))
        });
    }

    #[test]
    fn every_remove_shortcut_golden_replays() {
        replay("removeShortcut", |world, args| {
            Box::pin(remove_shortcut_with(world, args))
        });
    }

    #[test]
    fn every_add_to_steam_golden_replays() {
        replay("addToSteam", |world, args| {
            Box::pin(add_to_steam_with(world, args))
        });
    }

    /// The recordings hold what the TypeScript answered, which was nothing. The channel now answers whether the
    /// game is gone from Steam (WR-15): a rejection is unchanged, and every other reply is a boolean, `true` only
    /// where the golden scripts the op's answer as `true`.
    fn removal_reply_of(golden: &Value) -> Result<Value, String> {
        reply_of(golden).map(|_| {
            let scripted = &golden["scenario"]["rust"]["shortcuts_steam_remove"]["answer"];
            Value::Bool(scripted == &Value::Bool(true))
        })
    }

    #[test]
    fn every_remove_from_steam_golden_replays() {
        replay_expecting("removeFromSteam", removal_reply_of, |world, args| {
            Box::pin(remove_from_steam_with(world, args))
        });
    }

    #[test]
    fn every_is_added_to_steam_golden_replays() {
        replay("isAddedToSteam", |world, args| {
            Box::pin(is_added_to_steam_with(world, args))
        });
    }

    // ── A read changes nothing ───────────────────────────────────────────────────────────────────────

    /// One installed title over the real crate on a fake home: the ops run for real.
    struct OnDisk {
        root: PathBuf,
        ctx: gamelib_shortcuts::ctx::ShortcutsCtx,
    }

    impl ShortcutReads for OnDisk {
        fn host_os(&self) -> HostOs {
            HostOs::Mac
        }

        fn library_entry(
            &self,
            _runner: &'static str,
            _app_name: &str,
        ) -> ReadFuture<Result<Option<Value>, String>> {
            Box::pin(async { Ok(Some(json!({ "title": "Plain Game", "install": {} }))) })
        }

        fn global_settings(&self) -> ReadFuture<Result<Map<String, Value>, String>> {
            let settings = json!({
                "addDesktopShortcuts": true,
                "addStartMenuShortcuts": true,
                "addSteamShortcuts": false,
                "defaultSteamPath": self.root.join("steam").to_string_lossy(),
            });
            Box::pin(async move { Ok(settings.as_object().cloned().unwrap_or_default()) })
        }

        fn file_exists(&self, path: &Path) -> bool {
            path.exists()
        }

        fn gog_executable(&self, _app_name: &str) -> ReadFuture<Result<Value, String>> {
            panic!("a read asks no GOG executable")
        }

        fn gog_product_api(&self, _app_name: &str) -> ReadFuture<Result<Value, String>> {
            panic!("a read asks no product API")
        }

        fn call(&self, op: CrateOp, request: Value) -> ReadFuture<Result<Value, String>> {
            // The crate's sync facade refuses a tokio context, as in the shell: it runs on a plain thread.
            let answer = std::thread::scope(|scope| {
                scope
                    .spawn(|| gamelib_shortcuts::dispatch_sync(op.name(), &[request], &self.ctx))
                    .join()
                    .unwrap()
            });
            Box::pin(async move { answer })
        }

        fn log(&self, line: &'static str) {
            panic!("a read logs nothing: {line}")
        }
    }

    /// Every entry under `dir` by path: a file's bytes and modification time, a link's target, a directory's presence.
    fn tree(dir: &Path) -> BTreeMap<PathBuf, (Vec<u8>, Option<SystemTime>)> {
        let mut out = BTreeMap::new();
        for entry in std::fs::read_dir(dir).unwrap().flatten() {
            let path = entry.path();
            let meta = std::fs::symlink_metadata(&path).unwrap();
            if meta.file_type().is_symlink() {
                let target = std::fs::read_link(&path).unwrap();
                out.insert(
                    path,
                    (target.to_string_lossy().into_owned().into_bytes(), None),
                );
            } else if meta.is_dir() {
                out.extend(tree(&path));
                out.insert(path, (Vec::new(), None));
            } else {
                let bytes = std::fs::read(&path).unwrap();
                out.insert(path, (bytes, meta.modified().ok()));
            }
        }
        out
    }

    /// An [`OnDisk`] over the fake home `root`, with the real crate and the real `shortcuts.vdf` seam.
    fn on_disk(root: &Path) -> OnDisk {
        let paths = gamelib_shortcuts::ctx::ShortcutPaths {
            user_home: root.to_path_buf(),
            app_data: Some(root.join("appData")),
            desktop_dir: None,
            icon_folder: root.join("icons"),
            shell_exe: root.join("shell-exe"),
            cwd: root.to_path_buf(),
        };
        let ctx = crate::shortcuts_dispatch::build_ctx(
            Arc::new(StoreHost::new()),
            gamelib_shortcuts::ctx::Platform::Mac,
            paths,
            Vec::new(),
            Shutdown::new(),
        )
        .with_steam_files(Arc::new(crate::shortcuts_dispatch::ShellSteamShortcutsFile));
        OnDisk {
            root: root.to_path_buf(),
            ctx,
        }
    }

    /// One Steam user's `shortcuts.vdf` under `root`, holding one entry titled like the game for each of
    /// `launch_options`.
    fn steam_shortcuts(root: &Path, launch_options: &[&str]) -> PathBuf {
        let config = root.join("steam/userdata/123/config");
        std::fs::create_dir_all(&config).unwrap();
        let mut bytes = b"\x00shortcuts\x00".to_vec();
        for (index, options) in launch_options.iter().enumerate() {
            bytes.extend_from_slice(
                format!("\x00{index}\x00\x01AppName\x00Plain Game\x00\x01Exe\x00x\x00\x01LaunchOptions\x00{options}\x00\x08")
                    .as_bytes(),
            );
        }
        bytes.extend_from_slice(b"\x08\x08");
        let file = config.join("shortcuts.vdf");
        std::fs::write(&file, bytes).unwrap();
        file
    }

    /// The `LaunchOptions` GameLib writes for the [`OnDisk`] game.
    const GAMELIB_LAUNCH: &str = "gamelib://launch?appName=App&runner=legendary";

    /// WR-15: a same-titled entry that does not carry GameLib's launch URL stays, so the removal answers `false`
    /// and the next read still finds the game in Steam.
    #[test]
    fn a_removal_steam_kept_answers_false_and_leaves_the_file_as_it_was() {
        let home = FakeHome::new("gamelib-shortcuts-kept-");
        let world = on_disk(home.root());
        let file = steam_shortcuts(home.root(), &["x"]);
        let before = std::fs::read(&file).unwrap();
        let args = [json!("App"), json!("legendary")];
        assert_eq!(
            tauri::async_runtime::block_on(remove_from_steam_with(&world, &args)),
            Ok(json!(false))
        );
        assert_eq!(
            tauri::async_runtime::block_on(is_added_to_steam_with(&world, &args)),
            Ok(json!(true))
        );
        assert_eq!(std::fs::read(&file).unwrap(), before);
    }

    #[test]
    fn a_removal_of_gamelibs_own_entry_answers_true() {
        let home = FakeHome::new("gamelib-shortcuts-removed-");
        let world = on_disk(home.root());
        steam_shortcuts(home.root(), &[GAMELIB_LAUNCH]);
        let args = [json!("App"), json!("legendary")];
        assert_eq!(
            tauri::async_runtime::block_on(remove_from_steam_with(&world, &args)),
            Ok(json!(true))
        );
        assert_eq!(
            tauri::async_runtime::block_on(is_added_to_steam_with(&world, &args)),
            Ok(json!(false))
        );
    }

    /// Whether `file` still holds `text`.
    fn holds(file: &Path, text: &str) -> bool {
        let bytes = std::fs::read(file).unwrap();
        bytes.windows(text.len()).any(|at| at == text.as_bytes())
    }

    /// The user's own entry carries the game's title, so Steam still lists the game after GameLib's entry is out.
    /// `isAddedToSteam` matches by title alone, and the answer agrees with it.
    #[test]
    fn a_second_entry_with_the_title_counts_as_still_in_steam_and_is_left_alone() {
        let home = FakeHome::new("gamelib-shortcuts-twins-");
        let world = on_disk(home.root());
        let file = steam_shortcuts(home.root(), &[GAMELIB_LAUNCH, "users-own-entry"]);
        let args = [json!("App"), json!("legendary")];
        let remove = || tauri::async_runtime::block_on(remove_from_steam_with(&world, &args));
        assert_eq!(remove(), Ok(json!(false)));
        assert!(!holds(&file, GAMELIB_LAUNCH));
        assert!(holds(&file, "users-own-entry"));
        assert_eq!(
            tauri::async_runtime::block_on(is_added_to_steam_with(&world, &args)),
            Ok(json!(true))
        );
        let after = std::fs::read(&file).unwrap();
        assert_eq!(remove(), Ok(json!(false)));
        assert_eq!(std::fs::read(&file).unwrap(), after);
    }

    #[test]
    fn two_entries_gamelib_wrote_go_one_removal_at_a_time() {
        let home = FakeHome::new("gamelib-shortcuts-doubled-");
        let world = on_disk(home.root());
        let file = steam_shortcuts(home.root(), &[GAMELIB_LAUNCH, GAMELIB_LAUNCH]);
        let args = [json!("App"), json!("legendary")];
        let remove = || tauri::async_runtime::block_on(remove_from_steam_with(&world, &args));
        assert_eq!(remove(), Ok(json!(false)));
        assert!(holds(&file, GAMELIB_LAUNCH));
        assert_eq!(remove(), Ok(json!(true)));
        assert!(!holds(&file, GAMELIB_LAUNCH));
    }

    /// RET-01's prohibition: `shortcutsExists` and `isAddedToSteam` create, change and remove nothing, over a profile
    /// that holds both kinds of shortcut (both answer `true`, so both really looked).
    #[test]
    fn a_shortcut_read_leaves_every_file_as_it_was() {
        let home = FakeHome::new("gamelib-shortcuts-read-only-");
        let root = home.root().to_path_buf();
        let world = on_disk(&root);
        let add = json!({
            "game": {
                "appName": "App", "runner": "legendary", "title": "Plain Game", "isDlc": false,
                "canAddSteamShortcut": true
            },
            "settings": {
                "addDesktopShortcuts": true, "addStartMenuShortcuts": true, "addSteamShortcuts": false
            },
            "notify": false
        });
        let added =
            gamelib_shortcuts::dispatch_sync("shortcuts_add", &[add], &world.ctx).expect("added");
        assert_eq!(added["failed"], json!([]));
        steam_shortcuts(&root, &["x"]);

        let before = tree(&root);
        assert!(before.keys().any(|path| path.ends_with("Plain Game.app")));
        let args = [json!("App"), json!("legendary")];
        assert_eq!(
            tauri::async_runtime::block_on(shortcuts_exists_with(&world, &args)),
            Ok(json!(true))
        );
        assert_eq!(
            tauri::async_runtime::block_on(is_added_to_steam_with(&world, &args)),
            Ok(json!(true))
        );
        assert_eq!(tree(&root), before);
    }

    /// Every handler that reads a setting queues behind the writes sent before it. Each is called with no
    /// arguments, which it refuses before it reads the profile.
    #[test]
    fn every_handler_that_reads_settings_waits_for_the_writes_sent_before_it() {
        type Handler = fn(Arc<NativeCtx>, Vec<Value>) -> NativeFuture;
        let handlers: [(Handler, usize); 6] = [
            (add_shortcut, 1),
            (remove_shortcut, 1),
            (add_to_steam, 1),
            (remove_from_steam, 1),
            (is_added_to_steam, 1),
            (shortcuts_exists, 0),
        ];
        for (index, (handler, barriers)) in handlers.into_iter().enumerate() {
            let (ctx, reached) = crate::settings_native::barrier_probe_ctx();
            assert!(tauri::async_runtime::block_on(handler(ctx, Vec::new())).is_err());
            assert_eq!(
                reached.load(std::sync::atomic::Ordering::SeqCst),
                barriers,
                "handler {index}"
            );
        }
    }
}
