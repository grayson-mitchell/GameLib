//! The shell's settings writes.
//!
//! The boot's (98.1-04), run once from `run_setup` before the sidecar is spawned: the first `config.json`
//! of a fresh profile, then the `store/config.json` `settings` mirror brought in line with the global
//! settings. Local document writes only: no process, no network, no thread, and nothing is held past
//! return (T-98.1-08). A failure is one fixed log line and boot goes on.
//!
//! The sidecar's (98.1-05): [`apply_write_config`], the `settings_write_config` arm (its `settings_set` arm was retired
//! by 98.1-09). The write is the engine crate's one writer; what a change also has to do
//! (the GOG presence status) is started here. A refused write answers an error that names the refusal
//! only, never a value or an app name (T-98.1-12).
//!
//! The renderer's channels (98.1-07), slice `settings`: the `setSetting` send and the settings reads. The slice is one
//! durable FIFO worker, and a read first waits on [`settings_barrier`], so a change and the read after it are answered
//! in the order the renderer sent them. `writeConfig` (98.1-17), the install dialogs' save, waits on the same barrier and
//! is answered only once it is written. The slice's last two (98.1-17), `showUpdateSetting` and `hasExecutable`, read no
//! settings and wait for nothing. `changeTrayColor` (98.1-09) is a send of the same slice, so it applies the tray variant
//! the `setSetting` before it stored; [`boot_tray_sync`] applies the stored one once at boot.
//!
//! `changeLanguage` (98.1-09) is the slice's other send: it stores `language` through the writer, then empties the Epic
//! game info cache. The sidecar is not told, so the strings its TypeScript still produces (98.2 to 98.4 code) keep the old
//! language until the next launch; they go when 98.2 to 98.4 delete that code.

use std::sync::Arc;

use gamelib_app::exe_path;
use gamelib_core::emitter::FrontendEmitter;
use gamelib_engine::config::{
    game_settings, global_settings_merged, read_stored_game_config, SettingsFacts,
};
use gamelib_engine::ctx::EngineCtx;
use gamelib_engine::settings_write::{
    resync_settings_mirror, set_setting, write_fresh_profile, write_game_config, WriteRefusal,
};
use gamelib_steambridge::bottled::facts::bottle_game_settings;
use gamelib_steamlaunch::route::is_bottle_eligible;
use serde_json::{json, Map, Value};

use crate::game_native::{app_name_arg, parse_get_game_info};
use crate::inprocess_args::SettingsSetArgs;
use crate::ipc_contract::SettingsWriteConfigArgs;
use crate::native_router::{
    invalid_args, AppNativeHost, AppOp, CheckedReply, NativeCtx, NativeFuture, NativeHost,
    NativeSendJob, SendPayload,
};
use crate::{engine_dispatch, gog_dispatch, legendary_dispatch, shell_log, steambridge_dispatch};

/// The job name of [`settings_barrier`]'s no-op: not a channel the renderer can send.
pub(crate) const SETTINGS_BARRIER_JOB: &str = "settings:barrier";

/// The longest app name the renderer may send, in UTF-16 code units.
const APP_NAME_MAX_UTF16: usize = 4096;

/// The longest language tag the renderer may send, in UTF-16 code units.
const LANGUAGE_MAX_UTF16: usize = 35;

/// The boot step. Before `engine_dispatch::install` there is no context to write with.
pub(crate) fn boot_settings() {
    boot_settings_with(
        engine_dispatch::engine_ctx().map(Arc::as_ref),
        &boot_facts,
        &shell_log,
    );
}

/// The facts the factory defaults are built from: the process environment's, and the Steam root the
/// shell discovers. The sidecar is handed that root as `GAMELIB_STEAM_ROOT_DEFAULT`, so it is what the
/// TypeScript wrote into `defaultSteamPath` and what it still reads. Every shell settings write takes
/// these, so a global write fills a missing member with the same default the boot wrote.
pub(crate) fn boot_facts() -> SettingsFacts {
    SettingsFacts {
        steam_root_default: Some(gamelib_steamfiles::discover::discover_default().path),
        ..legendary_dispatch::settings_facts(&|key| std::env::var(key).ok())
    }
}

fn boot_settings_with(
    ctx: Option<&EngineCtx>,
    facts: &dyn Fn() -> SettingsFacts,
    log: &dyn Fn(&str),
) {
    let Some(ctx) = ctx else {
        log("settings boot: engine context not ready");
        return;
    };
    let facts = facts();
    report(log, "fresh profile", write_fresh_profile(ctx, &facts));
    // After the fresh profile, so a new install's mirror holds the defaults just written.
    report(log, "mirror resync", resync_settings_mirror(ctx, &facts));
}

/// One `setSetting`, `[{appName, key, value?}]`, `appName` `default` being the global settings, over a given context, with
/// the presence change as a seam. Answers `true`; a write that did not happen is an error.
fn apply_setting(
    ctx: Option<&EngineCtx>,
    facts: &dyn Fn() -> SettingsFacts,
    args: &[Value],
    presence_changed: &dyn Fn(bool),
) -> Result<Value, String> {
    const BAD_ARGS: &str = "settings_set:bad-args";
    SettingsSetArgs::from_args(args)?;
    // Read from the sent object: an absent `value` removes a key and a `null` one can be stored, and
    // the generated struct keeps neither apart.
    let [request] = args else {
        return Err(BAD_ARGS.to_string());
    };
    let (Some(app_name), Some(key)) = (
        request.get("appName").and_then(Value::as_str),
        request.get("key").and_then(Value::as_str),
    ) else {
        return Err(BAD_ARGS.to_string());
    };
    let ctx = ctx.ok_or_else(|| "settings_set:not-ready".to_string())?;
    let written = set_setting(ctx, &facts(), app_name, key, request.get("value"))
        .map_err(|refusal| format!("settings_set: {refusal:?}"))?;
    if app_name == "default" && key == "disableGOGPresence" && written.old != written.new {
        presence_changed(written.new.as_ref().and_then(Value::as_bool) == Some(true));
    }
    Ok(Value::Bool(true))
}

/// The `settings_write_config` arm (98.1-05): the install dialogs', the import's and the launch hook's
/// write of several of one game's keys, `[{appName, config}]`. Answers `true`; a write that did not happen
/// is an error. One refused key refuses the whole `config`.
pub(crate) fn apply_write_config(args: &[Value]) -> Result<Value, String> {
    apply_write_config_over(engine_dispatch::engine_ctx().map(Arc::as_ref), args)
}

/// [`apply_write_config`] over a given context.
pub(crate) fn apply_write_config_over(
    ctx: Option<&EngineCtx>,
    args: &[Value],
) -> Result<Value, String> {
    const BAD_ARGS: &str = "settings_write_config:bad-args";
    SettingsWriteConfigArgs::from_args(args)?;
    let [request] = args else {
        return Err(BAD_ARGS.to_string());
    };
    let (Some(app_name), Some(config)) = (
        request.get("appName").and_then(Value::as_str),
        request.get("config").and_then(Value::as_object),
    ) else {
        return Err(BAD_ARGS.to_string());
    };
    let ctx = ctx.ok_or_else(|| "settings_write_config:not-ready".to_string())?;
    write_game_config(ctx, app_name, config)
        .map_err(|refusal| format!("settings_write_config: {refusal:?}"))?;
    Ok(Value::Bool(true))
}

/// The `appName` member of a settings object: a non-empty string of at most 4096 UTF-16 units.
fn app_name_member(object: &Map<String, Value>) -> Result<&str, &'static str> {
    match object.get("appName") {
        Some(Value::String(name)) if name.is_empty() => Err("too_small"),
        Some(Value::String(name)) if name.encode_utf16().count() > APP_NAME_MAX_UTF16 => {
            Err("too_big")
        }
        Some(Value::String(name)) => Ok(name),
        _ => Err("invalid_type"),
    }
}

/// Decodes `setSetting`'s one object, `{ appName, key, value? }`: a non-empty app name of at most 4096 UTF-16
/// units, a string key and no other member. The object is carried whole, so an absent `value` (remove the key) and a
/// `null` one (store it) stay apart. Which keys and values are stored is the writer's to say.
pub(crate) fn parse_set_setting(args: &[Value]) -> Result<SendPayload, &'static str> {
    let [Value::Object(object)] = args else {
        return Err("bad-args");
    };
    if object
        .keys()
        .any(|member| !matches!(member.as_str(), "appName" | "key" | "value"))
    {
        return Err("unrecognized_keys");
    }
    app_name_member(object)?;
    if !matches!(object.get("key"), Some(Value::String(_))) {
        return Err("invalid_type");
    }
    Ok(SendPayload::SetSetting(args[0].clone()))
}

/// Decodes `changeTrayColor`: no argument.
pub(crate) fn parse_change_tray_color(args: &[Value]) -> Result<SendPayload, &'static str> {
    if !args.is_empty() {
        return Err("too_big");
    }
    Ok(SendPayload::ChangeTrayColor)
}

/// `changeTrayColor` on the `settings` slice worker: the variant stored by the writes sent before it, applied to the tray.
pub(crate) fn run_change_tray_color(ctx: &NativeCtx) -> Result<(), String> {
    apply_stored_tray_variant(
        engine_dispatch::engine_ctx().map(Arc::as_ref),
        &boot_facts,
        ctx.host.as_ref(),
    )
}

/// The boot step (98.1-09), run once from `run_setup` after [`boot_settings`] and after the tray is built: the tray shows
/// the stored variant. One document read on the main thread; nothing waits and nothing is held past return.
pub(crate) fn boot_tray_sync(app: &tauri::AppHandle) {
    boot_tray_sync_over(
        engine_dispatch::engine_ctx().map(Arc::as_ref),
        &boot_facts,
        &AppNativeHost(app.clone()),
        &shell_log,
    );
}

/// [`boot_tray_sync`] over a given context and host.
fn boot_tray_sync_over(
    engine: Option<&EngineCtx>,
    facts: &dyn Fn() -> SettingsFacts,
    host: &dyn NativeHost,
    log: &dyn Fn(&str),
) {
    if let Err(word) = apply_stored_tray_variant(engine, facts, host) {
        log(&format!("tray boot sync failed: {word}"));
    }
}

/// The stored `trayIconVariant` (migrated from the legacy `darkTrayIcon`, else `auto`), applied to the tray through the
/// host.
fn apply_stored_tray_variant(
    engine: Option<&EngineCtx>,
    facts: &dyn Fn() -> SettingsFacts,
    host: &dyn NativeHost,
) -> Result<(), String> {
    let engine = engine.ok_or_else(|| "changeTrayColor:not-ready".to_string())?;
    let variant = global_settings_merged(engine, &facts())
        .remove("trayIconVariant")
        .unwrap_or(Value::Null);
    host.app_call(AppOp::TraySetIcon, vec![json!({ "variant": variant })])
        .map(|_| ())
}

/// Decodes `changeLanguage`'s one argument: a non-empty string of at most 35 UTF-16 units. Which values are stored is
/// the writer's to say, and the value never names a path.
pub(crate) fn parse_change_language(args: &[Value]) -> Result<SendPayload, &'static str> {
    let [argument] = args else {
        return Err("bad-args");
    };
    let Value::String(language) = argument else {
        return Err("invalid_type");
    };
    if language.is_empty() {
        return Err("too_small");
    }
    if language.encode_utf16().count() > LANGUAGE_MAX_UTF16 {
        return Err("too_big");
    }
    Ok(SendPayload::ChangeLanguage(language.clone()))
}

/// `changeLanguage` on the `settings` slice worker: the language is stored, then the Epic game info cache is emptied so it
/// is fetched again in the new language. With no Legendary context there is no cache to empty.
pub(crate) fn run_change_language(language: &str) -> Result<(), String> {
    change_language_over(
        engine_dispatch::engine_ctx().map(Arc::as_ref),
        &boot_facts,
        language,
        &|| match legendary_dispatch::legendary_ctx() {
            Some(legendary) => gamelib_legendary::library::clear_cache(legendary, "gameinfo"),
            None => Ok(()),
        },
        &shell_log,
    );
    Ok(())
}

/// [`run_change_language`] over a given context, with the cache clear as a seam. The write comes first, so a failed clear
/// never loses the choice, and a failed write does not stop the clear. Each failure is one fixed line.
fn change_language_over(
    engine: Option<&EngineCtx>,
    facts: &dyn Fn() -> SettingsFacts,
    language: &str,
    clear_game_info: &dyn Fn() -> Result<(), String>,
    log: &dyn Fn(&str),
) {
    let value = Value::String(language.to_string());
    let saved = engine.is_some_and(|engine| {
        set_setting(engine, &facts(), "default", "language", Some(&value)).is_ok()
    });
    if !saved {
        log("changeLanguage: the language setting was not saved");
    }
    if clear_game_info().is_err() {
        log("changeLanguage: the Epic game info cache was not cleared");
    }
}

/// Waits until every settings write sent before this call has run: a native send is not ordered against a native
/// invoke, so every settings read queues one no-op behind the writes on the `settings` slice and awaits it. With no
/// slice queue (a bare test context) there is nothing to wait for. The wait ends with the worker: the slice is durable,
/// and a job refused because exit had begun answers an error.
pub(crate) async fn settings_barrier(ctx: &NativeCtx) -> Result<(), String> {
    let Some(queue) = ctx.settings_queue.get() else {
        return Ok(());
    };
    let (reply, mut reached) = CheckedReply::new();
    queue.enqueue(NativeSendJob {
        channel: SETTINGS_BARRIER_JOB,
        payload: SendPayload::SettingsBarrier(reply),
    })?;
    reached
        .recv()
        .await
        .ok_or_else(|| "settings: the call was dropped at exit".to_string())?
        .map(|_| ())
}

/// `setSetting` on the `settings` slice worker. A write the writer refuses or fails is an error, which the worker logs
/// (the refusal's name only, T-98.1-12), and a game's is also pushed to the renderer, which re-reads what is stored.
pub(crate) fn run_set_setting(ctx: &NativeCtx, request: Value) -> Result<(), String> {
    run_set_setting_over(
        engine_dispatch::engine_ctx().map(Arc::as_ref),
        &boot_facts,
        ctx.emitter.as_ref(),
        request,
        &gog_dispatch::on_presence_setting_changed,
    )
}

/// [`run_set_setting`] over a given context, emitter and presence seam.
fn run_set_setting_over(
    ctx: Option<&EngineCtx>,
    facts: &dyn Fn() -> SettingsFacts,
    emitter: &dyn FrontendEmitter,
    request: Value,
    presence_changed: &dyn Fn(bool),
) -> Result<(), String> {
    let member = |name: &str| {
        request
            .get(name)
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_string()
    };
    let (app_name, key) = (member("appName"), member("key"));
    let Err(refusal) = apply_setting(ctx, facts, &[request], presence_changed) else {
        return Ok(());
    };
    if app_name != "default" {
        emitter.emit(
            "gameSettingWriteFailed",
            vec![json!({ "appName": app_name, "key": key })],
        );
    }
    Err(refusal)
}

/// `requestAppSettings` (invoke, slice `settings`): the global settings over the factory defaults.
pub(crate) fn request_app_settings(ctx: Arc<NativeCtx>, args: Vec<Value>) -> NativeFuture {
    Box::pin(async move {
        if !args.is_empty() {
            return Err(invalid_args(
                "requestAppSettings",
                &["(args)"],
                &["too_big"],
            ));
        }
        request_app_settings_over(&ctx, engine_dispatch::engine_ctx().cloned(), boot_facts).await
    })
}

/// [`request_app_settings`] over a given engine context.
async fn request_app_settings_over(
    ctx: &NativeCtx,
    engine: Option<Arc<EngineCtx>>,
    facts: fn() -> SettingsFacts,
) -> Result<Value, String> {
    settings_barrier(ctx).await?;
    let engine = engine.ok_or_else(|| "requestAppSettings:not-ready".to_string())?;
    on_blocking("settings-app-read", move || {
        Value::Object(global_settings_merged(&engine, &facts()))
    })
    .await
}

/// A decoded `writeConfig`: the app name and the keys to store.
type ConfigWrite = (String, Map<String, Value>);

/// Decodes `writeConfig`'s one object, `{ appName, config }`: an app name as `setSetting`'s, an object `config` and no other
/// member. Which keys and values are stored is the writer's to say. A refusal is the argument's path and code.
fn parse_write_config(args: &[Value]) -> Result<ConfigWrite, (&'static str, &'static str)> {
    let [Value::Object(object)] = args else {
        return Err(("0", "invalid_type"));
    };
    if object
        .keys()
        .any(|member| !matches!(member.as_str(), "appName" | "config"))
    {
        return Err(("0", "unrecognized_keys"));
    }
    let app_name = app_name_member(object).map_err(|code| ("0.appName", code))?;
    let Some(Value::Object(config)) = object.get("config") else {
        return Err(("0.config", "invalid_type"));
    };
    Ok((app_name.to_string(), config.clone()))
}

/// `writeConfig` (invoke, slice `settings`): `[{appName, config}]`, the install dialogs' save of several of one game's keys.
/// Only the sent keys are merged (D-981-01). It is answered only once the write has returned, so a dialog that awaits it
/// installs on the saved settings.
pub(crate) fn write_config(ctx: Arc<NativeCtx>, args: Vec<Value>) -> NativeFuture {
    Box::pin(async move {
        write_config_over(
            &ctx,
            engine_dispatch::engine_ctx().cloned(),
            write_game_config,
            &args,
        )
        .await
    })
}

/// One write of several of a game's keys ([`write_game_config`]).
type GameWrite = fn(&EngineCtx, &str, &Map<String, Value>) -> Result<(), WriteRefusal>;

/// [`write_config`] over a given engine context. A write that did not happen answers an error that names the refusal only
/// (T-98.1-12), and a game's is also pushed to the renderer, which re-reads what is stored. One refused key refuses the
/// whole `config`.
async fn write_config_over(
    ctx: &NativeCtx,
    engine: Option<Arc<EngineCtx>>,
    write: GameWrite,
    args: &[Value],
) -> Result<Value, String> {
    let (app_name, config) = parse_write_config(args)
        .map_err(|(path, code)| invalid_args("writeConfig", &[path], &[code]))?;
    settings_barrier(ctx).await?;
    let key = config.keys().next().cloned().unwrap_or_default();
    let written = match engine {
        Some(engine) => {
            let game = app_name.clone();
            on_blocking("settings-config-write", move || {
                write(&engine, &game, &config)
                    .map_err(|refusal| format!("writeConfig: {refusal:?}"))
            })
            .await
            .and_then(|written| written)
        }
        None => Err("writeConfig:not-ready".to_string()),
    };
    let Err(word) = written else {
        return Ok(Value::Null);
    };
    shell_log(&format!("writeConfig failed: {word}"));
    if app_name != "default" {
        ctx.emitter.emit(
            "gameSettingWriteFailed",
            vec![json!({ "appName": app_name, "key": key })],
        );
    }
    Err(word)
}

/// `showUpdateSetting` (invoke, slice `settings`): whether the Settings screen offers the update check.
pub(crate) fn show_update_setting(_ctx: Arc<NativeCtx>, args: Vec<Value>) -> NativeFuture {
    Box::pin(async move {
        if !args.is_empty() {
            return Err(invalid_args("showUpdateSetting", &["(args)"], &["too_big"]));
        }
        Ok(Value::Bool(update_setting_shown(&|key| {
            std::env::var(key).ok()
        })))
    })
}

/// Everywhere but a Flatpak, which the store updates (`FLATPAK_ID` set and non-empty).
fn update_setting_shown(env: &dyn Fn(&str) -> Option<String>) -> bool {
    !legendary_dispatch::settings_facts(env).is_flatpak
}

/// `hasExecutable` (invoke, slice `settings`): `[executable]`, answered with a boolean only; the path found stays here
/// (T-98.1-15).
pub(crate) fn has_executable(_ctx: Arc<NativeCtx>, args: Vec<Value>) -> NativeFuture {
    Box::pin(async move {
        let env = std::env::vars_os()
            .map(|(key, value)| {
                (
                    key.to_string_lossy().into_owned(),
                    value.to_string_lossy().into_owned(),
                )
            })
            .collect();
        has_executable_over(env, &args).await
    })
}

/// [`has_executable`] over the environment it is handed.
async fn has_executable_over(env: Vec<(String, String)>, args: &[Value]) -> Result<Value, String> {
    if args.len() > 1 {
        return Err(invalid_args("hasExecutable", &["(args)"], &["too_big"]));
    }
    // The bounds of an executable name are an app name's: a non-empty string of at most 4096 UTF-16 units.
    let executable = app_name_arg(args.first())
        .map_err(|(path, code)| invalid_args("hasExecutable", &[path], &[code]))?;
    let platform = if cfg!(windows) {
        exe_path::Platform::Windows
    } else {
        exe_path::Platform::Posix
    };
    on_blocking("settings-has-executable", move || {
        let cwd = std::env::current_dir().unwrap_or_default();
        let found = exe_path::find_executable_on_path(&executable, &env, platform, &cwd);
        Value::Bool(found.is_some())
    })
    .await
}

/// What a game's settings read asks of the shell beyond the engine context's documents.
pub(crate) trait SettingsSources: Send + Sync {
    /// Whether this host is macOS, the one host a title can be bottle-eligible on.
    fn is_mac(&self) -> bool;
    /// Whether the Steam library holds the title.
    fn in_steam_library(&self, app_id: &str) -> bool;
    /// The Steam metadata cache's entry for the title, which eligibility reads.
    fn steam_metadata(&self, app_id: &str) -> Option<Value>;
    /// The Steam bottle's composed settings.
    fn bottle_settings(&self, engine: &Arc<EngineCtx>) -> Value;
}

/// The shell's production [`SettingsSources`]: the Steam library owner and the bottle composition of the bridge.
struct ShellSettingsSources;

impl SettingsSources for ShellSettingsSources {
    fn is_mac(&self) -> bool {
        cfg!(target_os = "macos")
    }

    fn in_steam_library(&self, app_id: &str) -> bool {
        gamelib_steamlib::dispatch::facade::current()
            .is_some_and(|owner| owner.get(app_id).is_some())
    }

    fn steam_metadata(&self, app_id: &str) -> Option<Value> {
        let owner = gamelib_steamlib::dispatch::facade::current()?;
        owner.metadata_entry(app_id).map(|entry| entry.to_value())
    }

    fn bottle_settings(&self, engine: &Arc<EngineCtx>) -> Value {
        steambridge_dispatch::bottle_settings(engine)
    }
}

/// Which rule may send a game's settings read to the Steam bottle.
#[derive(Clone, Copy)]
pub(crate) enum SteamRead {
    /// `requestGameSettings` names no runner: the Steam library holding the app is what makes it a Steam title (D-09).
    IfInLibrary,
    /// The read named the Steam runner.
    Named,
    /// The read named another runner.
    Never,
}

/// One game's settings: a bridged Steam title's bottle settings with its own over them, else `game_settings`.
async fn game_settings_over(
    ctx: &NativeCtx,
    engine: Option<Arc<EngineCtx>>,
    facts: fn() -> SettingsFacts,
    sources: Arc<dyn SettingsSources>,
    app_name: String,
    read: SteamRead,
) -> Result<Value, String> {
    settings_barrier(ctx).await?;
    let engine = engine.ok_or_else(|| "settings:not-ready".to_string())?;
    on_blocking("settings-game-read", move || {
        let steam = match read {
            SteamRead::IfInLibrary => sources.in_steam_library(&app_name),
            SteamRead::Named => true,
            SteamRead::Never => false,
        };
        if steam && is_bottle_eligible(sources.is_mac(), sources.steam_metadata(&app_name).as_ref())
        {
            let title = title_entry(&engine, &app_name);
            bottle_game_settings(sources.bottle_settings(&engine), title.as_ref())
        } else {
            Value::Object(game_settings(&engine, &facts(), &app_name))
        }
    })
    .await
}

/// A Steam title's own stored entry (`readStoredTitleConfig`): an app id is 1 to 10 digits.
fn title_entry(engine: &EngineCtx, app_id: &str) -> Option<Map<String, Value>> {
    if !(1..=10).contains(&app_id.len()) || !app_id.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    read_stored_game_config(engine, app_id)
}

/// `requestGameSettings` (invoke, slice `settings`): `[appName]`.
pub(crate) fn request_game_settings(ctx: Arc<NativeCtx>, args: Vec<Value>) -> NativeFuture {
    Box::pin(async move {
        if args.len() > 1 {
            return Err(invalid_args(
                "requestGameSettings",
                &["(args)"],
                &["too_big"],
            ));
        }
        let app_name = app_name_arg(args.first())
            .map_err(|(path, code)| invalid_args("requestGameSettings", &[path], &[code]))?;
        game_settings_over(
            &ctx,
            engine_dispatch::engine_ctx().cloned(),
            boot_facts,
            Arc::new(ShellSettingsSources),
            app_name,
            SteamRead::IfInLibrary,
        )
        .await
    })
}

/// `getGameSettings` (invoke, slice `settings`): `[appName, runner]`. A read that fails answers `null`.
pub(crate) fn get_game_settings(ctx: Arc<NativeCtx>, args: Vec<Value>) -> NativeFuture {
    Box::pin(async move {
        let (app_name, runner) = parse_get_game_info(&args)
            .map_err(|(path, code)| invalid_args("getGameSettings", &[path], &[code]))?;
        let read = game_settings_over(
            &ctx,
            engine_dispatch::engine_ctx().cloned(),
            boot_facts,
            Arc::new(ShellSettingsSources),
            app_name,
            if runner == "steam" {
                SteamRead::Named
            } else {
                SteamRead::Never
            },
        )
        .await;
        if let Err(word) = &read {
            shell_log(&format!("getGameSettings failed: {word}"));
        }
        Ok(or_null(read))
    })
}

/// `getGameSettings`' answer to a read that did not happen.
fn or_null(read: Result<Value, String>) -> Value {
    read.unwrap_or(Value::Null)
}

/// A settings read or write on the blocking pool (it opens documents, and the boot facts look for Steam on disk). It holds a
/// shutdown registrant for exactly as long as it runs.
async fn on_blocking<T: Send + 'static>(
    name: &'static str,
    work: impl FnOnce() -> T + Send + 'static,
) -> Result<T, String> {
    let registrant = gamelib_core::shutdown::global().register(name);
    let answer = tauri::async_runtime::spawn_blocking(work).await;
    drop(registrant);
    answer.map_err(|_| format!("{name}: the work did not finish"))
}

/// One fixed line per step. Fixed words only: a setting's value can be a secret, and a path names the
/// operator.
fn report(log: &dyn Fn(&str), step: &str, outcome: Result<bool, WriteRefusal>) {
    let word = match outcome {
        Ok(true) => "written",
        Ok(false) => "unchanged",
        Err(_) => "failed",
    };
    log(&format!("settings boot: {step} {word}"));
}

/// A context over `host` whose settings slice stores each `setSetting` over `engine` only after `delay`, and answers
/// barriers: a read that does not wait for a write sent before it sees the old value. For the tests of the handlers that
/// wait on one.
#[cfg(test)]
pub(crate) fn slow_set_setting_ctx(
    host: Arc<dyn NativeHost>,
    engine: Arc<EngineCtx>,
    delay: std::time::Duration,
) -> Arc<NativeCtx> {
    struct NullEmitter;
    impl FrontendEmitter for NullEmitter {
        fn emit(&self, _channel: &str, _args: Vec<Value>) {}
    }

    let ctx = Arc::new(NativeCtx::for_tests(host, None));
    let queue = crate::native_router::spawn_slice_worker_with(
        "settings",
        gamelib_core::shutdown::Shutdown::new(),
        true,
        move |job| match job.payload {
            SendPayload::SetSetting(request) => {
                std::thread::sleep(delay);
                run_set_setting_over(
                    Some(&engine),
                    &SettingsFacts::default,
                    &NullEmitter,
                    request,
                    &|_| {},
                )
            }
            SendPayload::SettingsBarrier(reply) => {
                reply.send(Ok(true));
                Ok(())
            }
            other => Err(format!("unexpected job: {other:?}")),
        },
    );
    let _ = ctx.settings_queue.set(queue);
    ctx
}

/// A context whose settings queue only answers barriers, and the count of those it answered, for the tests of the
/// handlers that wait on one.
#[cfg(test)]
pub(crate) fn barrier_probe_ctx() -> (Arc<NativeCtx>, Arc<std::sync::atomic::AtomicUsize>) {
    use std::sync::atomic::{AtomicUsize, Ordering};

    struct NoHost;
    impl NativeHost for NoHost {
        fn open_url(&self, _url: String) {}
        fn reveal_path(&self, _path: String) {}
    }

    let reached = Arc::new(AtomicUsize::new(0));
    let counter = Arc::clone(&reached);
    let ctx = Arc::new(NativeCtx::for_tests(Arc::new(NoHost), None));
    let queue = crate::native_router::spawn_slice_worker_with(
        "settings",
        gamelib_core::shutdown::Shutdown::new(),
        true,
        move |job| match job.payload {
            SendPayload::SettingsBarrier(reply) => {
                counter.fetch_add(1, Ordering::SeqCst);
                reply.send(Ok(true));
                Ok(())
            }
            other => Err(format!("unexpected job: {other:?}")),
        },
    );
    let _ = ctx.settings_queue.set(queue);
    (ctx, reached)
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;
    use std::path::{Path, PathBuf};
    use std::sync::{Arc, Mutex};
    use std::time::{Duration, SystemTime};

    use gamelib_core::clock::SystemClock;
    use gamelib_core::shutdown::Shutdown;
    use gamelib_engine::config::SettingsFacts;
    use gamelib_engine::ctx::{EngineCtx, EnginePaths, Platform};
    use gamelib_engine::settings_write::{write_game_config, WriteRefusal};
    use gamelib_store::host::StoreHost;
    use gamelib_store::schema::{schemas, Node};
    use gamelib_testutil::FakeHome;
    use serde_json::{json, Map, Value};

    use gamelib_core::emitter::FrontendEmitter;

    use super::{
        apply_setting, apply_stored_tray_variant, apply_write_config_over, boot_facts,
        boot_settings_with, boot_tray_sync_over, change_language_over, game_settings_over,
        has_executable_over, or_null, parse_change_language, parse_change_tray_color,
        parse_set_setting, request_app_settings_over, run_set_setting_over, settings_barrier,
        update_setting_shown, write_config_over, SettingsSources, SteamRead, SETTINGS_BARRIER_JOB,
    };
    use crate::inprocess_args::SettingsSetArgs;
    use crate::native_router::{
        spawn_slice_worker_with, AppOp, NativeCtx, NativeHost, NativeSendJob, SendPayload,
        SETTINGS_SLICE,
    };

    /// A fake profile with a context over it; the settings documents live under its root.
    struct Fake {
        home: FakeHome,
    }

    impl Fake {
        fn new() -> Fake {
            Fake {
                home: FakeHome::new("shell-settings-boot-"),
            }
        }

        /// A context as one process builds it: its own store host.
        fn context(root: &Path) -> EngineCtx {
            EngineCtx::new(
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
            )
        }

        /// One boot over this profile; the lines it logged.
        fn boot(&self) -> Vec<String> {
            boot(Some(&Fake::context(self.home.root())))
        }

        fn config(&self) -> PathBuf {
            self.home.root().join("app").join("config.json")
        }

        fn mirror(&self) -> PathBuf {
            self.home
                .root()
                .join("app")
                .join("store")
                .join("config.json")
        }
    }

    fn boot(ctx: Option<&EngineCtx>) -> Vec<String> {
        let lines = Mutex::new(Vec::new());
        boot_settings_with(ctx, &SettingsFacts::default, &|line| {
            lines.lock().unwrap().push(line.to_string())
        });
        lines.into_inner().unwrap()
    }

    fn write_config(fake: &Fake, request: Value) -> Result<Value, String> {
        apply_write_config_over(Some(&Fake::context(fake.home.root())), &[request])
    }

    fn parsed(path: &Path) -> Value {
        serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap()
    }

    /// The bytes and modification time of every file under `dir`, by path.
    fn tree(dir: &Path) -> BTreeMap<PathBuf, (Vec<u8>, SystemTime)> {
        let mut out = BTreeMap::new();
        for entry in std::fs::read_dir(dir).into_iter().flatten().flatten() {
            let path = entry.path();
            if path.is_dir() {
                out.extend(tree(&path));
            } else {
                let modified = std::fs::metadata(&path).unwrap().modified().unwrap();
                out.insert(path.clone(), (std::fs::read(&path).unwrap(), modified));
            }
        }
        out
    }

    #[test]
    fn a_boot_on_a_fresh_profile_writes_both_documents_and_says_so() {
        let fake = Fake::new();
        let lines = fake.boot();
        let config = parsed(&fake.config());
        assert_eq!(config["version"], json!("v2"));
        assert_eq!(
            parsed(&fake.mirror())["settings"],
            config["defaultSettings"]
        );
        assert_eq!(
            lines,
            [
                "settings boot: fresh profile written",
                "settings boot: mirror resync written"
            ]
        );
    }

    #[test]
    fn an_unreadable_mirror_says_failed_keeps_its_bytes_and_returns() {
        let fake = Fake::new();
        std::fs::create_dir_all(fake.mirror().parent().unwrap()).unwrap();
        // A store a newer GameLib wrote opens read-only.
        let newer = r#"{"settings":{},"__internal__":{"gamelib":{"schemaVersion":99}}}"#;
        std::fs::write(fake.mirror(), newer).unwrap();
        let lines = fake.boot();
        assert!(lines.contains(&"settings boot: mirror resync failed".to_string()));
        assert_eq!(std::fs::read_to_string(fake.mirror()).unwrap(), newer);
    }

    #[test]
    fn a_boot_over_an_existing_config_leaves_it_and_says_unchanged() {
        let fake = Fake::new();
        std::fs::create_dir_all(fake.config().parent().unwrap()).unwrap();
        let held = r#"{"defaultSettings":{"language":"fr"},"version":"v2"}"#;
        std::fs::write(fake.config(), held).unwrap();
        let lines = fake.boot();
        assert_eq!(std::fs::read_to_string(fake.config()).unwrap(), held);
        assert!(lines.contains(&"settings boot: fresh profile unchanged".to_string()));
    }

    #[test]
    fn a_boot_that_cannot_write_says_failed_and_returns() {
        let fake = Fake::new();
        // A file where the app folder should be: nothing under it can be written.
        std::fs::write(fake.home.root().join("app"), "").unwrap();
        let lines = fake.boot();
        assert_eq!(
            lines,
            [
                "settings boot: fresh profile failed",
                "settings boot: mirror resync failed"
            ]
        );
    }

    #[test]
    fn idempotency_a_second_boot_writes_nothing() {
        let fake = Fake::new();
        fake.boot();
        let before = tree(fake.home.root());
        assert!(!before.is_empty());
        let lines = fake.boot();
        assert_eq!(tree(fake.home.root()), before);
        assert_eq!(
            lines,
            [
                "settings boot: fresh profile unchanged",
                "settings boot: mirror resync unchanged"
            ]
        );
    }

    #[test]
    fn a_boot_without_an_engine_context_skips_with_one_line() {
        assert_eq!(boot(None), ["settings boot: engine context not ready"]);
    }

    #[test]
    fn the_boot_facts_carry_the_steam_root_the_sidecar_is_handed() {
        let found = gamelib_steamfiles::discover::discover_default().path;
        assert_eq!(boot_facts().steam_root_default, Some(found));
    }

    /// One `settings_set` call over this profile, and the presence changes it asked for.
    fn set(fake: &Fake, args: Value) -> (Result<Value, String>, Vec<bool>) {
        let ctx = Fake::context(fake.home.root());
        let asked = Mutex::new(Vec::new());
        let answer = apply_setting(Some(&ctx), &SettingsFacts::default, &[args], &|disabled| {
            asked.lock().unwrap().push(disabled)
        });
        (answer, asked.into_inner().unwrap())
    }

    fn game(fake: &Fake, app: &str) -> Value {
        parsed(
            &fake
                .home
                .root()
                .join("app")
                .join("GamesConfig")
                .join(format!("{app}.json")),
        )
    }

    #[test]
    fn a_global_set_writes_the_document_and_a_game_set_only_its_key() {
        let fake = Fake::new();
        fake.boot();
        let (answer, _) = set(
            &fake,
            json!({"appName": "default", "key": "language", "value": "de"}),
        );
        assert_eq!(answer, Ok(Value::Bool(true)));
        assert_eq!(parsed(&fake.config())["defaultSettings"]["language"], "de");
        assert_eq!(parsed(&fake.mirror())["settings"]["language"], "de");

        let (answer, _) = set(
            &fake,
            json!({"appName": "app-a", "key": "showFps", "value": true}),
        );
        assert_eq!(answer, Ok(Value::Bool(true)));
        assert_eq!(game(&fake, "app-a")["app-a"], json!({"showFps": true}));
    }

    #[test]
    fn a_null_value_is_stored_where_the_setting_is_nullable_and_an_absent_one_removes() {
        let fake = Fake::new();
        fake.boot();
        let (answer, _) = set(
            &fake,
            json!({"appName": "default", "key": "focusRow", "value": null}),
        );
        assert_eq!(answer, Ok(Value::Bool(true)));
        assert_eq!(
            parsed(&fake.config())["defaultSettings"].get("focusRow"),
            Some(&Value::Null)
        );

        set(
            &fake,
            json!({"appName": "app-a", "key": "engineOverride", "value": "crossover"}),
        )
        .0
        .unwrap();
        set(
            &fake,
            json!({"appName": "app-a", "key": "showFps", "value": true}),
        )
        .0
        .unwrap();
        set(&fake, json!({"appName": "app-a", "key": "engineOverride"}))
            .0
            .unwrap();
        assert_eq!(game(&fake, "app-a")["app-a"], json!({"showFps": true}));
    }

    #[test]
    fn a_refused_or_malformed_set_answers_an_error_without_the_value_and_writes_nothing() {
        let fake = Fake::new();
        fake.boot();
        let before = tree(fake.home.root());
        let secret = "s3cret-value";
        for (args, error) in [
            (
                json!({"appName": "../config", "key": "language", "value": secret}),
                "settings_set: BadAppName",
            ),
            (
                json!({"appName": "default", "key": "engineOverride", "value": secret}),
                "settings_set: BadEngineOverride",
            ),
            (
                json!({"appName": "default", "key": "maxWorkers", "value": secret}),
                "settings_set: BadValue",
            ),
            (
                json!({"appName": 7, "key": "language", "value": secret}),
                "settings_set:bad-args",
            ),
            (
                json!({"appName": "default", "key": 7, "value": secret}),
                "settings_set:bad-args",
            ),
            (json!(secret), "settings_set:bad-args"),
        ] {
            let (answer, asked) = set(&fake, args);
            assert_eq!(answer, Err(error.to_string()));
            assert!(asked.is_empty());
        }
        assert_eq!(tree(fake.home.root()), before);
        assert_eq!(
            apply_setting(
                None,
                &SettingsFacts::default,
                &[json!({"appName": "default", "key": "language", "value": "de"})],
                &|_| {}
            ),
            Err("settings_set:not-ready".to_string())
        );
    }

    #[test]
    fn a_config_write_merges_its_keys_and_copies_no_other_setting() {
        let fake = Fake::new();
        fake.boot();
        set(
            &fake,
            json!({"appName": "app-a", "key": "showFps", "value": true}),
        )
        .0
        .unwrap();
        let wine = json!({"bin": "/w/wine64", "name": "Wine", "type": "wine"});
        assert_eq!(
            write_config(
                &fake,
                json!({"appName": "app-a", "config": {"winePrefix": "/p", "wineVersion": wine}})
            ),
            Ok(Value::Bool(true))
        );
        assert_eq!(
            game(&fake, "app-a")["app-a"],
            json!({"showFps": true, "winePrefix": "/p", "wineVersion": wine})
        );
    }

    #[test]
    fn a_refused_or_malformed_config_write_answers_an_error_and_writes_nothing() {
        let fake = Fake::new();
        fake.boot();
        let before = tree(fake.home.root());
        let secret = "s3cret-value";
        for (args, error) in [
            (
                json!({"appName": "default", "config": {"winePrefix": secret}}),
                "settings_write_config: BadAppName",
            ),
            (
                json!({"appName": "../config", "config": {"winePrefix": secret}}),
                "settings_write_config: BadAppName",
            ),
            (
                json!({"appName": "app-a", "config": {"winePrefix": secret, "engineOverride": secret}}),
                "settings_write_config: BadEngineOverride",
            ),
            (
                json!({"appName": "app-a", "config": {"winePrefix": secret, "maxWorkers": 2}}),
                "settings_write_config: UnknownKey",
            ),
            (
                json!({"appName": "app-a", "config": secret}),
                "settings_write_config:bad-args",
            ),
            (json!(secret), "settings_write_config:bad-args"),
        ] {
            assert_eq!(write_config(&fake, args), Err(error.to_string()));
        }
        assert_eq!(tree(fake.home.root()), before);
        assert_eq!(
            apply_write_config_over(None, &[json!({"appName": "app-a", "config": {}})]),
            Err("settings_write_config:not-ready".to_string())
        );
    }

    #[test]
    fn only_a_changed_global_disable_gog_presence_asks_for_the_presence_change() {
        let fake = Fake::new();
        fake.boot();
        let toggle = |app: &str, value: bool| {
            set(
                &fake,
                json!({"appName": app, "key": "disableGOGPresence", "value": value}),
            )
            .1
        };
        assert_eq!(toggle("default", true), [true]);
        assert_eq!(toggle("default", true), Vec::<bool>::new());
        assert_eq!(toggle("default", false), [false]);
        let (_, asked) = set(
            &fake,
            json!({"appName": "default", "key": "language", "value": "de"}),
        );
        assert!(asked.is_empty());
    }

    /// A host that opens and reveals nothing.
    struct NoHost;

    impl NativeHost for NoHost {
        fn open_url(&self, _url: String) {}
        fn reveal_path(&self, _path: String) {}
    }

    /// Every push, by channel and args.
    #[derive(Default)]
    struct Pushes(Mutex<Vec<(String, Vec<Value>)>>);

    impl FrontendEmitter for Pushes {
        fn emit(&self, channel: &str, args: Vec<Value>) {
            self.0.lock().unwrap().push((channel.to_string(), args));
        }
    }

    /// A native context whose settings queue writes over `engine`, each write late by `delay`, so a read
    /// that does not wait for it sees the old value.
    fn slow_settings_ctx(engine: Arc<EngineCtx>, delay: Duration) -> Arc<NativeCtx> {
        slow_settings_ctx_over(engine, delay, Arc::new(TrayHost::default()))
    }

    /// [`slow_settings_ctx`] whose tray changes reach `host`.
    fn slow_settings_ctx_over(
        engine: Arc<EngineCtx>,
        delay: Duration,
        host: Arc<TrayHost>,
    ) -> Arc<NativeCtx> {
        let ctx = Arc::new(NativeCtx::for_tests(Arc::new(NoHost), None));
        let queue =
            spawn_slice_worker_with(SETTINGS_SLICE, Shutdown::new(), true, move |job| match job
                .payload
            {
                SendPayload::SetSetting(request) => {
                    std::thread::sleep(delay);
                    run_set_setting_over(
                        Some(&engine),
                        &SettingsFacts::default,
                        &Pushes::default(),
                        request,
                        &|_| {},
                    )
                }
                SendPayload::ChangeTrayColor => {
                    apply_stored_tray_variant(Some(&engine), &SettingsFacts::default, host.as_ref())
                }
                SendPayload::ChangeLanguage(language) => {
                    std::thread::sleep(delay);
                    change_language_over(
                        Some(&engine),
                        &SettingsFacts::default,
                        &language,
                        &|| Ok(()),
                        &|line| panic!("a change over a context logs nothing: {line}"),
                    );
                    Ok(())
                }
                SendPayload::SettingsBarrier(reply) => {
                    reply.send(Ok(true));
                    Ok(())
                }
                other => Err(format!("unexpected job: {other:?}")),
            });
        let _ = ctx.settings_queue.set(queue);
        ctx
    }

    fn send(ctx: &NativeCtx, args: Value) {
        ctx.settings_queue
            .get()
            .unwrap()
            .enqueue(NativeSendJob {
                channel: "setSetting",
                payload: parse_set_setting(&[args]).expect("a valid send"),
            })
            .unwrap();
    }

    /// A host that records the app operations asked of it.
    #[derive(Default)]
    struct TrayHost(Mutex<Vec<(AppOp, Vec<Value>)>>);

    impl TrayHost {
        fn calls(&self) -> Vec<(AppOp, Vec<Value>)> {
            self.0.lock().unwrap().clone()
        }
    }

    impl NativeHost for TrayHost {
        fn open_url(&self, _url: String) {}
        fn reveal_path(&self, _path: String) {}
        fn app_call(&self, op: AppOp, args: Vec<Value>) -> Result<Value, String> {
            self.0.lock().unwrap().push((op, args));
            Ok(Value::Null)
        }
    }

    fn tray_call(variant: &str) -> (AppOp, Vec<Value>) {
        (AppOp::TraySetIcon, vec![json!({ "variant": variant })])
    }

    /// The boot's tray sync over this profile; what it asked of the app.
    fn boot_tray(fake: &Fake) -> Vec<(AppOp, Vec<Value>)> {
        let host = TrayHost::default();
        boot_tray_sync_over(
            Some(&Fake::context(fake.home.root())),
            &SettingsFacts::default,
            &host,
            &|line| panic!("a sync over a context logs nothing: {line}"),
        );
        host.calls()
    }

    #[test]
    fn a_tray_change_sent_after_a_set_applies_the_new_variant_once() {
        let fake = Fake::new();
        fake.boot();
        let engine = Arc::new(Fake::context(fake.home.root()));
        let host = Arc::new(TrayHost::default());
        let ctx = slow_settings_ctx_over(
            Arc::clone(&engine),
            Duration::from_millis(100),
            Arc::clone(&host),
        );
        send(
            &ctx,
            json!({"appName": "default", "key": "trayIconVariant", "value": "dark"}),
        );
        ctx.settings_queue
            .get()
            .unwrap()
            .enqueue(NativeSendJob {
                channel: "changeTrayColor",
                payload: parse_change_tray_color(&[]).expect("a valid send"),
            })
            .unwrap();
        tauri::async_runtime::block_on(settings_barrier(&ctx)).expect("the slice runs");
        assert_eq!(host.calls(), [tray_call("dark")]);
    }

    #[test]
    fn the_stored_tray_variant_is_migrated_from_the_legacy_key_and_defaults_to_auto() {
        for (stored, variant) in [
            (r#"{}"#, "auto"),
            (r#"{"darkTrayIcon":true}"#, "dark"),
            (r#"{"darkTrayIcon":false}"#, "light"),
            (
                r#"{"darkTrayIcon":true,"trayIconVariant":"light"}"#,
                "light",
            ),
        ] {
            let fake = Fake::new();
            std::fs::create_dir_all(fake.config().parent().unwrap()).unwrap();
            std::fs::write(
                fake.config(),
                format!(r#"{{"defaultSettings":{stored},"version":"v2"}}"#),
            )
            .unwrap();
            assert_eq!(boot_tray(&fake), [tray_call(variant)], "{stored}");
        }
    }

    #[test]
    fn a_tray_sync_without_an_engine_context_logs_one_line_and_leaves_the_tray() {
        let host = TrayHost::default();
        let lines = Mutex::new(Vec::new());
        boot_tray_sync_over(None, &SettingsFacts::default, &host, &|line| {
            lines.lock().unwrap().push(line.to_string())
        });
        assert!(host.calls().is_empty());
        assert_eq!(
            lines.into_inner().unwrap(),
            ["tray boot sync failed: changeTrayColor:not-ready"]
        );
    }

    #[test]
    fn a_tray_send_takes_no_argument() {
        assert_eq!(
            parse_change_tray_color(&[]),
            Ok(SendPayload::ChangeTrayColor)
        );
        for args in [vec![json!("dark")], vec![Value::Null]] {
            assert_eq!(parse_change_tray_color(&args), Err("too_big"), "{args:?}");
        }
    }

    /// The stored global language, or nothing.
    fn stored_language(fake: &Fake) -> Value {
        parsed(&fake.config())["defaultSettings"]["language"].clone()
    }

    /// One language change over this profile: the language stored when the cache was cleared (one entry per clear) and
    /// the lines logged.
    fn change_language(
        fake: &Fake,
        language: &str,
        clear: Result<(), String>,
    ) -> (Vec<Value>, Vec<String>) {
        let at_clear = Mutex::new(Vec::new());
        let lines = Mutex::new(Vec::new());
        change_language_over(
            Some(&Fake::context(fake.home.root())),
            &SettingsFacts::default,
            language,
            &|| {
                at_clear.lock().unwrap().push(stored_language(fake));
                clear.clone()
            },
            &|line| lines.lock().unwrap().push(line.to_string()),
        );
        (at_clear.into_inner().unwrap(), lines.into_inner().unwrap())
    }

    #[test]
    fn a_language_change_is_stored_before_the_game_info_cache_is_cleared() {
        let fake = Fake::new();
        fake.boot();
        let (at_clear, lines) = change_language(&fake, "de", Ok(()));
        assert_eq!(at_clear, [json!("de")]);
        assert!(lines.is_empty(), "{lines:?}");
        assert_eq!(stored_language(&fake), "de");
        assert_eq!(parsed(&fake.mirror())["settings"]["language"], "de");
    }

    #[test]
    fn a_failed_cache_clear_logs_one_line_and_keeps_the_saved_language() {
        let fake = Fake::new();
        fake.boot();
        let (at_clear, lines) = change_language(&fake, "de", Err("/Users/someone".to_string()));
        assert_eq!(at_clear.len(), 1);
        assert_eq!(
            lines,
            ["changeLanguage: the Epic game info cache was not cleared"]
        );
        assert_eq!(stored_language(&fake), "de");
    }

    #[test]
    fn a_language_that_cannot_be_saved_logs_one_line_and_the_cache_is_still_cleared() {
        let cleared = Mutex::new(0);
        let lines = Mutex::new(Vec::new());
        change_language_over(
            None,
            &SettingsFacts::default,
            "de",
            &|| {
                *cleared.lock().unwrap() += 1;
                Ok(())
            },
            &|line| lines.lock().unwrap().push(line.to_string()),
        );
        assert_eq!(*cleared.lock().unwrap(), 1);
        assert_eq!(
            lines.into_inner().unwrap(),
            ["changeLanguage: the language setting was not saved"]
        );
    }

    #[test]
    fn a_language_send_is_refused_unless_it_is_one_short_string() {
        let long = "x".repeat(35);
        for language in ["de", "pt_BR", long.as_str()] {
            assert_eq!(
                parse_change_language(&[json!(language)]),
                Ok(SendPayload::ChangeLanguage(language.to_string()))
            );
        }
        for (args, code) in [
            (vec![], "bad-args"),
            (vec![json!("de"), json!("fr")], "bad-args"),
            (vec![json!("")], "too_small"),
            (vec![json!("x".repeat(36))], "too_big"),
            (vec![json!(1)], "invalid_type"),
            (vec![Value::Null], "invalid_type"),
        ] {
            assert_eq!(parse_change_language(&args), Err(code), "{args:?}");
        }
    }

    #[test]
    fn a_read_sent_after_a_language_change_answers_the_new_language() {
        let fake = Fake::new();
        fake.boot();
        let engine = Arc::new(Fake::context(fake.home.root()));
        let ctx = slow_settings_ctx(Arc::clone(&engine), Duration::from_millis(100));
        send(
            &ctx,
            json!({"appName": "default", "key": "language", "value": "fr"}),
        );
        ctx.settings_queue
            .get()
            .unwrap()
            .enqueue(NativeSendJob {
                channel: "changeLanguage",
                payload: parse_change_language(&[json!("de")]).expect("a valid send"),
            })
            .unwrap();
        let read = tauri::async_runtime::block_on(request_app_settings_over(
            &ctx,
            Some(engine),
            SettingsFacts::default,
        ))
        .expect("the read answers");
        assert_eq!(read["language"], "de");
    }

    /// The `setSetting` decode's key list is hand-kept since 98.1-09 (`inprocess_args.rs`): every key the writer stores
    /// must be in it, or a setting added to the schema is silently refused.
    #[test]
    fn the_set_decode_knows_every_key_the_writer_stores() {
        for shape in [&schemas().settings_global, &schemas().settings_game] {
            let Node::Object { members, .. } = shape else {
                panic!("a settings shape is an object");
            };
            assert!(!members.is_empty());
            for key in members.keys() {
                let request = json!({"appName": "default", "key": key});
                assert!(SettingsSetArgs::from_args(&[request]).is_ok(), "{key}");
            }
        }
    }

    #[test]
    fn a_read_sent_after_a_set_answers_the_new_value() {
        let fake = Fake::new();
        fake.boot();
        let engine = Arc::new(Fake::context(fake.home.root()));
        let ctx = slow_settings_ctx(Arc::clone(&engine), Duration::from_millis(100));
        send(
            &ctx,
            json!({"appName": "default", "key": "language", "value": "de"}),
        );
        let read = tauri::async_runtime::block_on(request_app_settings_over(
            &ctx,
            Some(engine),
            SettingsFacts::default,
        ))
        .expect("the read answers");
        assert_eq!(read["language"], "de");
    }

    #[test]
    fn a_read_answers_the_stored_settings_over_the_defaults_and_writes_none() {
        let fake = Fake::new();
        let engine = Arc::new(Fake::context(fake.home.root()));
        let ctx = Arc::new(NativeCtx::for_tests(Arc::new(NoHost), None));
        let read = |engine: &Arc<EngineCtx>| {
            tauri::async_runtime::block_on(request_app_settings_over(
                &ctx,
                Some(Arc::clone(engine)),
                SettingsFacts::default,
            ))
            .expect("the read answers")
        };

        // No `config.json`: the factory defaults, and a read creates none.
        let fresh = read(&engine);
        assert_eq!(fresh["enableSteamNativeInstall"], true);
        assert_eq!(fresh["dismissedSignInNotices"], json!([]));
        assert_eq!(fresh["focusRow"], Value::Null);
        assert!(!fake.config().exists());

        // A profile written before a key existed reads its default; a stored value wins.
        std::fs::create_dir_all(fake.config().parent().unwrap()).unwrap();
        std::fs::write(
            fake.config(),
            r#"{"defaultSettings":{"enableSteamNativeInstall":false},"version":"v2"}"#,
        )
        .unwrap();
        let engine = Arc::new(Fake::context(fake.home.root()));
        let stored = read(&engine);
        assert_eq!(stored["enableSteamNativeInstall"], false);
        assert_eq!(stored["dismissedSignInNotices"], json!([]));
    }

    #[test]
    fn a_barrier_with_no_queue_does_not_wait_and_is_no_channel_the_renderer_sends() {
        let ctx = NativeCtx::for_tests(Arc::new(NoHost), None);
        assert_eq!(
            tauri::async_runtime::block_on(settings_barrier(&ctx)),
            Ok(())
        );
        assert!(crate::ipc_contract::NATIVE_SEND_CHANNELS
            .binary_search(&SETTINGS_BARRIER_JOB)
            .is_err());
    }

    #[test]
    fn a_set_setting_send_is_refused_unless_it_is_one_object_with_a_name_and_a_key() {
        for args in [
            vec![],
            vec![json!(null)],
            vec![json!({"key": "language", "value": "de"})],
            vec![json!({"appName": "", "key": "language"})],
            vec![json!({"appName": 7, "key": "language"})],
            vec![json!({"appName": "a".repeat(4097), "key": "language"})],
            vec![json!({"appName": "default"})],
            vec![json!({"appName": "default", "key": 7})],
            vec![json!({"appName": "default", "key": "language", "extra": 1})],
            vec![
                json!({"appName": "default", "key": "language"}),
                json!("extra"),
            ],
        ] {
            assert!(parse_set_setting(&args).is_err(), "{args:?}");
        }
        // The object is carried whole: an absent value and a null one stay apart.
        for request in [
            json!({"appName": "default", "key": "focusRow"}),
            json!({"appName": "default", "key": "focusRow", "value": null}),
        ] {
            assert_eq!(
                parse_set_setting(std::slice::from_ref(&request)),
                Ok(SendPayload::SetSetting(request))
            );
        }
    }

    #[test]
    fn a_refused_per_game_set_pushes_the_failure_once_and_a_global_or_written_one_none() {
        let fake = Fake::new();
        fake.boot();
        let engine = Fake::context(fake.home.root());
        let secret = "s3cret-value";
        let run = |engine: Option<&EngineCtx>, request: Value| {
            let pushes = Pushes::default();
            let answer =
                run_set_setting_over(engine, &SettingsFacts::default, &pushes, request, &|_| {});
            (answer, pushes.0.into_inner().unwrap())
        };

        let refused = json!({"appName": "app-a", "key": "engineOverride", "value": secret});
        let (answer, pushes) = run(Some(&engine), refused.clone());
        assert_eq!(answer, Err("settings_set: BadEngineOverride".to_string()));
        let failure = vec![(
            "gameSettingWriteFailed".to_string(),
            vec![json!({"appName": "app-a", "key": "engineOverride"})],
        )];
        assert_eq!(pushes, failure);

        // A write that fails for want of a context is as loud as a refused one.
        let (answer, pushes) = run(None, refused);
        assert_eq!(answer, Err("settings_set:not-ready".to_string()));
        assert_eq!(pushes, failure);

        let (answer, pushes) = run(
            Some(&engine),
            json!({"appName": "default", "key": "maxWorkers", "value": secret}),
        );
        assert_eq!(answer, Err("settings_set: BadValue".to_string()));
        assert!(pushes.is_empty());

        let (answer, pushes) = run(
            Some(&engine),
            json!({"appName": "app-a", "key": "showFps", "value": true}),
        );
        assert_eq!(answer, Ok(()));
        assert!(pushes.is_empty());
        assert_eq!(game(&fake, "app-a")["app-a"], json!({"showFps": true}));
    }

    /// A Mac whose Steam library holds `library`, with one bridged title's metadata and a fixed bottle.
    struct Sources {
        mac: bool,
        library: &'static [&'static str],
    }

    /// The title whose metadata says it has no Mac build.
    const BRIDGED: &str = "1245620";

    impl SettingsSources for Sources {
        fn is_mac(&self) -> bool {
            self.mac
        }

        fn in_steam_library(&self, app_id: &str) -> bool {
            self.library.contains(&app_id)
        }

        fn steam_metadata(&self, app_id: &str) -> Option<Value> {
            (app_id == BRIDGED).then(|| json!({"platformsCaptured": true, "is_mac_native": false}))
        }

        fn bottle_settings(&self, _engine: &Arc<EngineCtx>) -> Value {
            json!({"wineCrossoverBottle": "GameLibSteam", "launcherArgs": "--global"})
        }
    }

    /// One game settings read over `fake`.
    fn read_game(fake: &Fake, sources: Sources, app: &str, read: SteamRead) -> Value {
        let ctx = NativeCtx::for_tests(Arc::new(NoHost), None);
        tauri::async_runtime::block_on(game_settings_over(
            &ctx,
            Some(Arc::new(Fake::context(fake.home.root()))),
            SettingsFacts::default,
            Arc::new(sources),
            app.to_string(),
            read,
        ))
        .expect("the read answers")
    }

    fn mac_with(library: &'static [&'static str]) -> Sources {
        Sources { mac: true, library }
    }

    /// What `game_settings` itself answers for `app` over `fake`.
    fn own_settings(fake: &Fake, app: &str) -> Value {
        Value::Object(gamelib_engine::config::game_settings(
            &Fake::context(fake.home.root()),
            &SettingsFacts::default(),
            app,
        ))
    }

    fn with_title_settings(fake: &Fake) {
        for (key, value) in [("launcherArgs", "-title"), ("engineOverride", "crossover")] {
            set(
                fake,
                json!({"appName": BRIDGED, "key": key, "value": value}),
            )
            .0
            .unwrap();
        }
    }

    /// The bottle settings of [`Sources`] with [`with_title_settings`] over them.
    fn bottled() -> Value {
        json!({
            "wineCrossoverBottle": "GameLibSteam",
            "launcherArgs": "-title",
            "engineOverride": "crossover",
            "steamEngineOverride": "crossover",
        })
    }

    #[test]
    fn a_bridged_title_the_steam_library_has_answers_the_bottle_settings_with_its_own_over_them() {
        let fake = Fake::new();
        fake.boot();
        with_title_settings(&fake);
        assert_eq!(
            read_game(&fake, mac_with(&[BRIDGED]), BRIDGED, SteamRead::IfInLibrary),
            bottled()
        );
        // A read that names the Steam runner asks no library, as the Steam router did not.
        assert_eq!(
            read_game(&fake, mac_with(&[]), BRIDGED, SteamRead::Named),
            bottled()
        );
    }

    #[test]
    fn an_app_the_steam_library_lacks_answers_game_settings() {
        // The D-09 gate: eligibility alone never sends a read with no runner to the bottle.
        let fake = Fake::new();
        fake.boot();
        with_title_settings(&fake);
        assert_eq!(
            read_game(&fake, mac_with(&[]), BRIDGED, SteamRead::IfInLibrary),
            own_settings(&fake, BRIDGED)
        );
    }

    #[test]
    fn a_title_that_is_not_bottle_eligible_or_another_runners_read_answers_game_settings() {
        let fake = Fake::new();
        fake.boot();
        with_title_settings(&fake);
        let own = own_settings(&fake, BRIDGED);
        assert_ne!(own, bottled());
        // In the library with no metadata that rules out a Mac build.
        assert_eq!(
            read_game(&fake, mac_with(&["220"]), "220", SteamRead::IfInLibrary),
            own_settings(&fake, "220")
        );
        // Any host but macOS.
        let linux = Sources {
            mac: false,
            library: &[BRIDGED],
        };
        assert_eq!(read_game(&fake, linux, BRIDGED, SteamRead::Named), own);
        // Another runner's read of the same name.
        assert_eq!(
            read_game(&fake, mac_with(&[BRIDGED]), BRIDGED, SteamRead::Never),
            own
        );
    }

    #[test]
    fn a_game_read_waits_for_the_write_sent_before_it() {
        let fake = Fake::new();
        fake.boot();
        let engine = Arc::new(Fake::context(fake.home.root()));
        let ctx = slow_settings_ctx(Arc::clone(&engine), Duration::from_millis(100));
        send(
            &ctx,
            json!({"appName": "app-a", "key": "showFps", "value": true}),
        );
        let read = tauri::async_runtime::block_on(game_settings_over(
            &ctx,
            Some(engine),
            SettingsFacts::default,
            Arc::new(mac_with(&[])),
            "app-a".to_string(),
            SteamRead::Never,
        ))
        .expect("the read answers");
        assert_eq!(read["showFps"], true);
    }

    #[test]
    fn a_game_read_that_cannot_happen_is_an_error_and_null_for_the_runner_read() {
        let ctx = NativeCtx::for_tests(Arc::new(NoHost), None);
        let read = tauri::async_runtime::block_on(game_settings_over(
            &ctx,
            None,
            SettingsFacts::default,
            Arc::new(mac_with(&[])),
            "app-a".to_string(),
            SteamRead::IfInLibrary,
        ));
        assert_eq!(read, Err("settings:not-ready".to_string()));
        assert_eq!(or_null(read), Value::Null);
        assert_eq!(or_null(Ok(json!({"a": 1}))), json!({"a": 1}));
    }

    /// What a `writeConfig` answered, and each push's channel and arguments.
    type Saved = (Result<Value, String>, Vec<(String, Vec<Value>)>);

    /// One native `writeConfig` over `fake`, and what it pushed.
    fn save(fake: &Fake, args: &[Value]) -> Saved {
        let pushes = Arc::new(Pushes::default());
        let mut ctx = NativeCtx::for_tests(Arc::new(NoHost), None);
        ctx.emitter = pushes.clone();
        let answer = tauri::async_runtime::block_on(write_config_over(
            &ctx,
            Some(Arc::new(Fake::context(fake.home.root()))),
            write_game_config,
            args,
        ));
        let pushed = pushes.0.lock().unwrap().clone();
        (answer, pushed)
    }

    /// A write that stays busy, so a reply that does not wait for it arrives first.
    fn slow_write(
        engine: &EngineCtx,
        app_name: &str,
        config: &Map<String, Value>,
    ) -> Result<(), WriteRefusal> {
        std::thread::sleep(Duration::from_millis(200));
        write_game_config(engine, app_name, config)
    }

    #[test]
    fn a_config_save_is_answered_only_after_it_is_written() {
        let fake = Fake::new();
        fake.boot();
        let ctx = NativeCtx::for_tests(Arc::new(NoHost), None);
        let answer = tauri::async_runtime::block_on(write_config_over(
            &ctx,
            Some(Arc::new(Fake::context(fake.home.root()))),
            slow_write,
            &[json!({"appName": "app-a", "config": {"winePrefix": "/p", "showFps": true}})],
        ));
        // Read right after the reply: the install dialogs install on it.
        assert_eq!(answer, Ok(Value::Null));
        assert_eq!(
            game(&fake, "app-a")["app-a"],
            json!({"winePrefix": "/p", "showFps": true})
        );
    }

    #[test]
    fn a_config_save_waits_for_the_set_sent_before_it() {
        let fake = Fake::new();
        fake.boot();
        let engine = Arc::new(Fake::context(fake.home.root()));
        let ctx = slow_settings_ctx(Arc::clone(&engine), Duration::from_millis(100));
        send(
            &ctx,
            json!({"appName": "app-a", "key": "showFps", "value": false}),
        );
        let answer = tauri::async_runtime::block_on(write_config_over(
            &ctx,
            Some(engine),
            write_game_config,
            &[json!({"appName": "app-a", "config": {"showFps": true}})],
        ));
        assert_eq!(answer, Ok(Value::Null));
        // Later than the send, so the save's value is the one stored.
        tauri::async_runtime::block_on(settings_barrier(&ctx)).unwrap();
        assert_eq!(game(&fake, "app-a")["app-a"], json!({"showFps": true}));
    }

    #[test]
    fn a_config_save_merges_only_the_keys_it_was_sent() {
        let fake = Fake::new();
        fake.boot();
        set(
            &fake,
            json!({"appName": "app-a", "key": "showFps", "value": true}),
        )
        .0
        .unwrap();
        let (answer, pushes) = save(
            &fake,
            &[json!({"appName": "app-a", "config": {"winePrefix": "/p"}})],
        );
        assert_eq!(answer, Ok(Value::Null));
        assert!(pushes.is_empty());
        assert_eq!(
            game(&fake, "app-a")["app-a"],
            json!({"showFps": true, "winePrefix": "/p"})
        );
    }

    /// D-981-01 end to end: what the download dialog sends is all that joins the keys already set.
    #[test]
    fn an_install_dialogs_save_adds_only_the_keys_it_sends() {
        let fake = Fake::new();
        fake.boot();
        set(
            &fake,
            json!({"appName": "app-a", "key": "showFps", "value": true}),
        )
        .0
        .unwrap();
        let wine = json!({"bin": "/w/wine64", "name": "Wine", "type": "wine"});
        let config =
            json!({"winePrefix": "/p", "wineVersion": wine, "wineCrossoverBottle": "bottle"});
        let (answer, pushes) = save(&fake, &[json!({"appName": "app-a", "config": config})]);
        assert_eq!(answer, Ok(Value::Null));
        assert!(pushes.is_empty());
        assert_eq!(
            game(&fake, "app-a")["app-a"],
            json!({
                "showFps": true,
                "winePrefix": "/p",
                "wineVersion": wine,
                "wineCrossoverBottle": "bottle"
            })
        );
    }

    #[test]
    fn an_empty_config_save_writes_nothing() {
        let fake = Fake::new();
        fake.boot();
        let before = tree(fake.home.root());
        let (answer, pushes) = save(&fake, &[json!({"appName": "app-a", "config": {}})]);
        assert_eq!(answer, Ok(Value::Null));
        assert!(pushes.is_empty());
        assert_eq!(tree(fake.home.root()), before);
    }

    #[test]
    fn a_refused_config_save_names_the_refusal_only_and_pushes_a_games_failure() {
        let fake = Fake::new();
        fake.boot();
        let before = tree(fake.home.root());
        let secret = "s3cret-value";
        // The global settings are not a game's: refused, and no game to push for.
        let (answer, pushes) = save(
            &fake,
            &[json!({"appName": "default", "config": {"winePrefix": secret}})],
        );
        assert_eq!(answer, Err("writeConfig: BadAppName".to_string()));
        assert!(pushes.is_empty());
        for (config, error) in [
            (
                json!({"engineOverride": secret}),
                "writeConfig: BadEngineOverride",
            ),
            (json!({"maxWorkers": secret}), "writeConfig: UnknownKey"),
        ] {
            let (answer, pushes) = save(&fake, &[json!({"appName": "app-a", "config": config})]);
            assert_eq!(answer, Err(error.to_string()));
            let key = config.as_object().unwrap().keys().next().unwrap().clone();
            assert_eq!(
                pushes,
                [(
                    "gameSettingWriteFailed".to_string(),
                    vec![json!({"appName": "app-a", "key": key})]
                )]
            );
        }
        assert_eq!(tree(fake.home.root()), before);
        let ctx = NativeCtx::for_tests(Arc::new(NoHost), None);
        assert_eq!(
            tauri::async_runtime::block_on(write_config_over(
                &ctx,
                None,
                write_game_config,
                &[json!({"appName": "app-a", "config": {"showFps": true}})],
            )),
            Err("writeConfig:not-ready".to_string())
        );
    }

    #[test]
    fn a_config_save_is_refused_unless_it_is_one_object_with_a_name_and_a_config() {
        let fake = Fake::new();
        fake.boot();
        let before = tree(fake.home.root());
        for args in [
            vec![],
            vec![json!(null)],
            vec![json!({"config": {}})],
            vec![json!({"appName": "", "config": {}})],
            vec![json!({"appName": 7, "config": {}})],
            vec![json!({"appName": "a".repeat(4097), "config": {}})],
            vec![json!({"appName": "app-a"})],
            vec![json!({"appName": "app-a", "config": "nope"})],
            vec![json!({"appName": "app-a", "config": null})],
            vec![json!({"appName": "app-a", "config": {"showFps": true}, "extra": 1})],
            vec![json!({"appName": "app-a", "config": {}}), json!("extra")],
        ] {
            let (answer, pushes) = save(&fake, &args);
            let error = answer.expect_err("refused");
            assert!(error.contains("writeConfig"), "{error}");
            assert!(!error.ends_with(":not-ready"), "{args:?}: {error}");
            assert!(pushes.is_empty());
        }
        assert_eq!(tree(fake.home.root()), before);
    }

    #[test]
    fn the_update_setting_is_shown_unless_this_is_a_flatpak() {
        let shown = |value: Option<&str>| {
            update_setting_shown(&|key| {
                (key == "FLATPAK_ID")
                    .then(|| value.map(str::to_string))
                    .flatten()
            })
        };
        assert!(shown(None));
        assert!(shown(Some("")));
        assert!(!shown(Some("io.github.gamelib")));
    }

    #[test]
    fn has_executable_answers_only_whether_one_was_found() {
        let asked = |env: Vec<(String, String)>, args: &[Value]| {
            tauri::async_runtime::block_on(has_executable_over(env, args))
        };
        // This test binary is an executable file, named absolutely: its path is never answered.
        let exe = std::env::current_exe().unwrap();
        assert_eq!(
            asked(Vec::new(), &[json!(exe.to_str().unwrap())]),
            Ok(Value::Bool(true))
        );
        assert_eq!(
            asked(Vec::new(), &[json!("gamelib-no-such-executable")]),
            Ok(Value::Bool(false))
        );
        for args in [
            vec![],
            vec![json!("")],
            vec![json!(5)],
            vec![json!("a".repeat(4097))],
            vec![json!("wine"), json!("extra")],
        ] {
            let error = asked(Vec::new(), &args).expect_err("refused");
            assert!(error.contains("hasExecutable"), "{error}");
            assert!(!error.ends_with(":unimplemented"), "{args:?}: {error}");
        }
    }

    #[test]
    fn run_setup_runs_the_step_after_the_engine_context_and_before_the_sidecar() {
        let main = include_str!("main.rs");
        let body = &main[main.find("\nfn run_setup(").unwrap()..];
        let at = |needle: &str| body.find(needle).unwrap_or_else(|| panic!("{needle}"));
        let step = at("settings_native::boot_settings();");
        assert!(at("engine_dispatch::install(") < step);
        assert!(step < at("legendary_dispatch::install("));
        assert!(step < at("NativeRouter::new("));
        assert!(step < at("spawn_sidecar_state(app"));
    }
}
