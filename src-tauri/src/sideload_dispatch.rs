//! The shell's side of the sideloaded-game services (Phase 92.3, STO-03, D-17, D-20, D-21): the one [`SideloadCtx`], its real
//! ports ([`ShellSideloadPorts`]) and the in-process arms over the Tauri-free `gamelib-sideload` crate. The sideload twin of
//! `nile_dispatch.rs`.
//!
//! The shell calls these ops in process; there is no Node process. `sideload_stop` is called by `game_control_native.rs` and
//! `sideload_uninstall` by `uninstall_native.rs`, both through [`rpc_sideload_op`]. The file also holds the native `addNewApp`
//! send, which `native_router.rs` runs on the slice's one FIFO worker. The renderer reaches none of the arms directly.
//!
//! One `Arc<SideloadCtx>` is built in `run_setup` right after the Amazon context, over that same `Arc<LaunchCtx>`: a runner call
//! shares the launch context's abort table and shutdown token. Building it spawns nothing and waits on nothing. An op before
//! [`install`] answers `<op>:not-ready`.
//!
//! What the shell supplies and the crate never reads: the platform (`cfg!(target_os)`) and, per call, the launcher's process facts
//! ([`launch_hosts`]: the runner host, the prepare host and the tools host), which are the shell's own, never a caller's argument (T-88.1-14, T-88.1-26).
//! `sideload_stop` runs through [`gamelib_sideload::dispatch_sync_with_steps`] over the launcher steps built from those facts, not
//! the plain dispatch (whose default hosts hold an empty process environment, enough for the tracked kill but not for the
//! `wineboot -k` fallback).
//!
//! T-92.3-17 (T-28-04 / T-91-43): nothing here formats an argument, a path, an executable or an app name into a log line or an error.
//! A rejected call answers the fixed `<op>:bad-args` literal, before and after the install, and the crate decodes the arguments
//! strictly again.

use super::*;

use serde_json::json;

use gamelib_engine::config::{self as engine_config, SettingsFacts};
use gamelib_engine::jsutil::js_truthy;
use gamelib_launch::ctx::LaunchCtx;
use gamelib_safety::wire::{RemoveReply, Reply, Request};
use gamelib_sideload::ctx::{Platform, PortFuture, SideloadCtx, SideloadPorts};
use gamelib_sideload::launch::{GamelibLaunchSteps, LaunchHosts};

use gamelib_log::{Level, Prefix};

use crate::inprocess_args::{SideloadStopArgs, SideloadUninstallArgs};
use crate::native_router::SendPayload;

/// The one context, set once by [`install`].
static SIDELOAD_CTX: OnceLock<Arc<SideloadCtx>> = OnceLock::new();

/// The installed context, or `None` before [`install`] (and in a unit test that built its own).
pub(crate) fn sideload_ctx() -> Option<&'static Arc<SideloadCtx>> {
    SIDELOAD_CTX.get()
}

/// The platform the crate is told about (it never asks the OS itself).
fn platform() -> Platform {
    if cfg!(target_os = "macos") {
        Platform::Mac
    } else if cfg!(target_os = "windows") {
        Platform::Windows
    } else {
        Platform::Linux
    }
}

/// Builds the context from its parts. Split from [`install`] so a unit test can build one over a fake home. Nothing here spawns,
/// connects or waits.
pub(crate) fn build_ctx(launch: Arc<LaunchCtx>, platform: Platform) -> SideloadCtx {
    build_ctx_with(launch, platform, PortCalls::shell())
}

/// [`build_ctx`] over the dispatcher calls the ports make: a unit test hands recording stubs, production hands the shell's own.
pub(crate) fn build_ctx_with(
    launch: Arc<LaunchCtx>,
    platform: Platform,
    calls: PortCalls,
) -> SideloadCtx {
    // The ports read the library and the settings through a context of their own that shares the launch context (the store host)
    // and has the crate's local ports, so a port never re-enters the context that holds it.
    let reader = SideloadCtx::new(Arc::clone(&launch), platform);
    SideloadCtx::new(launch, platform).with_ports(Arc::new(ShellSideloadPorts { reader, calls }))
}

/// Builds the one context and stores it. Called from `run_setup` after the Amazon context; without a launch context there is
/// nothing to build over and every sideload channel keeps answering not-ready. A second call is ignored (the first context
/// stays). Spawns nothing and waits on nothing.
pub(crate) fn install(_app: &AppHandle) {
    let Some(launch) = launch_dispatch::launch_ctx() else {
        return;
    };
    // A second call keeps the first context.
    drop(SIDELOAD_CTX.set(Arc::new(build_ctx(Arc::clone(launch), platform()))));
}

/// One call into a shell dispatcher that already owns the work (`shortcuts_dispatch`, `info_dispatch`, `safety_dispatch`): the
/// arguments the channel takes in, the answer or the dispatcher's own fixed error text out. A unit test hands a recording stub.
pub(crate) type PortCall = Arc<dyn Fn(&[Value]) -> Result<Value, String> + Send + Sync>;

/// The dispatcher calls the ports make, and the one process fact they read (the discovered Steam root, a settings default).
#[derive(Clone)]
pub(crate) struct PortCalls {
    pub(crate) shortcuts_add: PortCall,
    pub(crate) shortcuts_remove: PortCall,
    pub(crate) shortcuts_steam_remove: PortCall,
    pub(crate) recent_remove: PortCall,
    pub(crate) check_removal: PortCall,
    pub(crate) remove_tree: PortCall,
    /// The Steam root GameLib discovers for this host: the factory default of `defaultSteamPath`, as the shell reads it at start.
    pub(crate) steam_root: Arc<dyn Fn() -> Option<String> + Send + Sync>,
}

impl PortCalls {
    /// The shell's own dispatchers. The removal goes through `safety_dispatch`, the one place that pauses the store workers around
    /// a delete of app data and evicts what it deleted, and that runs the `gamelib-safety` guard (every target re-checked).
    pub(crate) fn shell() -> PortCalls {
        PortCalls {
            shortcuts_add: Arc::new(shortcuts_dispatch::rpc_shortcuts_add),
            shortcuts_remove: Arc::new(shortcuts_dispatch::rpc_shortcuts_remove),
            shortcuts_steam_remove: Arc::new(shortcuts_dispatch::rpc_shortcuts_steam_remove),
            recent_remove: Arc::new(info_dispatch::rpc_info_recent_remove),
            check_removal: Arc::new(safety_dispatch::rpc_safety_check_removal),
            remove_tree: Arc::new(safety_dispatch::rpc_safety_remove_tree),
            steam_root: Arc::new(|| Some(gamelib_steamfiles::discover::discover_default().path)),
        }
    }
}

/// The fixed word of a port that could not run: the dispatcher was not installed, the call failed or its answer was not the shape
/// the crate reads. Never a path, a title or an argument (T-92.3-17).
const PORT_UNAVAILABLE: &str = "unavailable";
const PORT_FAILED: &str = "rust-invoke-failed";

/// What the shell hands the sideload crate's ports (92.3-06, 92.2-14 carry-forward 1): the shortcut writes, the Steam shortcut, the
/// recent-games list and the guarded removal, each through the dispatcher that already owns it.
///
/// **No other removal path (T-92.3-15).** The only delete a port can reach is `remove_tree`, which forwards to
/// `safety_dispatch`'s `safety_remove_tree` (the `gamelib-safety` guard re-checks every target before it deletes); `check_removal`
/// is read-only. This file holds no file or directory deletion of its own, which a test over the production source holds.
///
/// **The shortcut arguments come from the library (T-92.3-16).** The port is handed only the app name; the game's title, art,
/// install path and executable are read from the stored library entry and the settings from the stored global config, never from
/// anything a caller sent. An entry the library no longer holds (the uninstall removes it before the shortcut steps run, a
/// quirk copied from the TypeScript) is the empty-title sentinel, which the shortcut ops refuse without touching a file.
pub(crate) struct ShellSideloadPorts {
    /// A sideload context with the crate's local ports, over the same launch context: how a port reads the library and the settings.
    reader: SideloadCtx,
    calls: PortCalls,
}

/// A JSON string field, or `None` for an absent or `null` one (`value ?? undefined`).
fn text_field(value: &Value, key: &str) -> Option<String> {
    value.get(key).and_then(Value::as_str).map(str::to_string)
}

/// `ShortcutGame` for `runner`'s game, from its library entry: the TypeScript's `shortcutInputs` (the sideload ports, and the download
/// manager's post-run step for gog, legendary and nile). The entry is `{}` for a game the library
/// does not hold: an empty title (which the ops refuse) and no Steam capability. The app name is the port's own, so the strict
/// decode of the channel still passes.
pub(crate) fn shortcut_game(runner: &str, app_name: &str, entry: &Value) -> Value {
    let install = entry.get("install").unwrap_or(&Value::Null);
    let mut game = serde_json::Map::new();
    game.insert("appName".to_string(), json!(app_name));
    game.insert("runner".to_string(), json!(runner));
    game.insert(
        "title".to_string(),
        json!(text_field(entry, "title").unwrap_or_default()),
    );
    game.insert(
        "isDlc".to_string(),
        json!(install.get("is_dlc") == Some(&Value::Bool(true))),
    );
    for (key, from, source) in [
        ("artSquare", "art_square", entry),
        ("artCover", "art_cover", entry),
        ("artLogo", "art_logo", entry),
        ("installPath", "install_path", install),
        ("executable", "executable", install),
    ] {
        if let Some(text) = text_field(source, from) {
            game.insert(key.to_string(), json!(text));
        }
    }
    // `storeCapabilities[info.runner].canAddSteamShortcut`: true for a sideloaded, GOG, Epic or Amazon game, false for the
    // library's `{}` sentinel.
    game.insert(
        "canAddSteamShortcut".to_string(),
        json!(text_field(entry, "runner").as_deref() == Some(runner)),
    );
    Value::Object(game)
}

/// `ShortcutSettings` from the stored global settings: the three switches as JavaScript truthiness and the Steam path when there
/// is one.
pub(crate) fn shortcut_settings(settings: &serde_json::Map<String, Value>) -> Value {
    let flag = |key: &str| settings.get(key).is_some_and(js_truthy);
    let mut out = serde_json::Map::new();
    out.insert(
        "addDesktopShortcuts".to_string(),
        json!(flag("addDesktopShortcuts")),
    );
    out.insert(
        "addStartMenuShortcuts".to_string(),
        json!(flag("addStartMenuShortcuts")),
    );
    out.insert(
        "addSteamShortcuts".to_string(),
        json!(flag("addSteamShortcuts")),
    );
    if let Some(path) = settings.get("defaultSteamPath").and_then(Value::as_str) {
        out.insert("defaultSteamPath".to_string(), json!(path));
    }
    Value::Object(out)
}

/// Runs `call` on a plain thread and waits for it without blocking the runtime. The shortcut dispatchers drive their own crate
/// runtime and refuse a tokio thread (`wrong-thread`), and a tokio blocking thread is still inside a runtime, so a port cannot call
/// them where it runs. The thread holds a `Shutdown` registrant for its whole life, so an exit that begins waits for the call (the
/// dispatchers carry their own bounds). `Err(())` is any failure to run or answer.
pub(crate) async fn call_on_thread(
    shutdown: &gamelib_core::shutdown::Shutdown,
    call: &PortCall,
    args: Vec<Value>,
) -> Result<Result<Value, String>, ()> {
    let registrant = shutdown.register("sideload-port");
    let (tx, rx) = tokio::sync::oneshot::channel();
    let call = Arc::clone(call);
    std::thread::Builder::new()
        .name("sideload-port".to_string())
        .spawn(move || {
            let _held = registrant;
            // A receiver that went away (the op was cut by an exit) needs no answer.
            drop(tx.send(call(&args)));
        })
        .map_err(|_| ())?;
    rx.await.map_err(|_| ())
}

impl ShellSideloadPorts {
    /// The stored global settings the shortcut ops read.
    fn settings(&self) -> Value {
        let facts = SettingsFacts {
            steam_root_default: (self.calls.steam_root)(),
            ..crate::legendary_dispatch::settings_facts(&|key| std::env::var(key).ok())
        };
        shortcut_settings(&engine_config::global_settings_merged(
            &self.reader.launch.engine,
            &facts,
        ))
    }

    /// The game's `ShortcutGame`, from the stored library entry.
    fn game(&self, app_name: &str) -> Value {
        shortcut_game(
            "sideload",
            app_name,
            &gamelib_sideload::library::game_info(&self.reader, app_name),
        )
    }

    /// One dispatcher call answered as success or the fixed word of the port. The dispatcher's own text is dropped: it can name a file.
    async fn run(&self, call: &PortCall, arg: Value, failed: &'static str) -> Result<(), String> {
        match call_on_thread(self.reader.shutdown(), call, vec![arg]).await {
            Ok(Ok(_)) => Ok(()),
            Ok(Err(text)) if text.ends_with(":not-ready") => Err(PORT_UNAVAILABLE.to_string()),
            Ok(Err(_)) | Err(()) => Err(failed.to_string()),
        }
    }

    /// One safety call: the request through the dispatcher's strict decode, the answer read back as the crate's own reply type.
    async fn safety<T: serde::de::DeserializeOwned>(
        &self,
        call: &PortCall,
        request: &Request,
    ) -> Result<T, String> {
        let arg = serde_json::to_value(request).map_err(|_| PORT_FAILED.to_string())?;
        let answer = call_on_thread(self.reader.shutdown(), call, vec![arg])
            .await
            .map_err(|()| PORT_FAILED.to_string())?
            .map_err(|_| PORT_FAILED.to_string())?;
        serde_json::from_value(answer).map_err(|_| PORT_FAILED.to_string())
    }
}

impl SideloadPorts for ShellSideloadPorts {
    fn add_shortcuts<'a>(&'a self, app_name: &'a str) -> PortFuture<'a, Result<(), String>> {
        Box::pin(async move {
            // `notify: false`: the store manager's add shows nothing, and a partial failure rejects.
            let arg = json!({ "game": self.game(app_name), "settings": self.settings(), "notify": false });
            self.run(&self.calls.shortcuts_add, arg, "shortcuts-failed")
                .await
        })
    }

    fn remove_shortcuts<'a>(&'a self, app_name: &'a str) -> PortFuture<'a, Result<(), String>> {
        Box::pin(async move {
            let arg = json!({ "game": self.game(app_name), "notify": false });
            self.run(&self.calls.shortcuts_remove, arg, "shortcuts-failed")
                .await
        })
    }

    fn remove_steam_shortcut<'a>(
        &'a self,
        app_name: &'a str,
    ) -> PortFuture<'a, Result<(), String>> {
        Box::pin(async move {
            let arg = json!({ "game": self.game(app_name), "settings": self.settings() });
            self.run(
                &self.calls.shortcuts_steam_remove,
                arg,
                "steam-shortcut-failed",
            )
            .await
        })
    }

    fn remove_recent<'a>(&'a self, app_name: &'a str) -> PortFuture<'a, Result<(), String>> {
        Box::pin(async move {
            let arg = json!({ "appName": app_name });
            self.run(&self.calls.recent_remove, arg, "recent-games-failed")
                .await
        })
    }

    fn check_removal<'a>(&'a self, request: &'a Request) -> PortFuture<'a, Result<Reply, String>> {
        Box::pin(async move { self.safety(&self.calls.check_removal, request).await })
    }

    fn remove_tree<'a>(
        &'a self,
        request: &'a Request,
    ) -> PortFuture<'a, Result<RemoveReply, String>> {
        Box::pin(async move { self.safety(&self.calls.remove_tree, request).await })
    }
}

/// The generated decode of each channel's own arguments (the contract's strict zod tuples, read as the shell's `from_args`), by
/// op: a bad call is the fixed `<op>:bad-args` before anything else happens, never echoing what was sent. An op with no generated
/// decode here is not an arm and is refused the same way.
fn generated_decode(op: &str, args: &[Value]) -> Result<(), String> {
    match op {
        "sideload_stop" => SideloadStopArgs::from_args(args).map(|_| ()),
        "sideload_uninstall" => SideloadUninstallArgs::from_args(args).map(|_| ()),
        _ => Err([op, ":bad-args"].concat()),
    }
}

/// The most arguments each op takes from the shell's own callers. The generated decode reads the leading values and ignores a surplus, so a
/// call with too many is refused here with the fixed text.
fn max_args(op: &str) -> usize {
    match op {
        "sideload_stop" | "sideload_uninstall" => 1,
        _ => 0,
    }
}

/// The ops that run over the launcher steps and so need the shell's process facts.
const STEP_OPS: &[&str] = &["sideload_stop"];

/// The launcher's process facts, read from this process and never taken from a caller: the environment a child inherits and the
/// `PATH`, the prepare step's host and the tool facts the wine finish step runs under. A fact that does not read back (it cannot:
/// the shell builds each as the crate's own shape, which the tests below hold) is logged and left empty rather than failing a stop.
fn launch_hosts() -> LaunchHosts {
    LaunchHosts {
        runner: launch_dispatch::decoded_host(launch_dispatch::runner_host()),
        prepare: launch_dispatch::decoded_host(launch_dispatch::prepare_host()),
        tools: wine_dispatch::tools_host(),
    }
}

/// The body of the sideload arms over a given context and hosts: `op` is the op the arm names (a string literal the parity test
/// holds equal to the arm's own name), `args` are what the shell's caller sent. The generated decode and the arity run first, so a bad
/// call is the same fixed `<op>:bad-args` before and after the install, then `<op>:not-ready` without a context, then the crate
/// over the launcher steps the shell builds from `hosts` (taken only once the context is there). These arms run on the
/// dispatcher's worker thread for this one request, never inside a runtime, so the crate's own synchronous entry drives the op.
pub(crate) fn rpc_sideload_op_over(
    ctx: Option<&Arc<SideloadCtx>>,
    op: &'static str,
    args: &[Value],
    hosts: impl FnOnce() -> LaunchHosts,
) -> Result<Value, String> {
    generated_decode(op, args)?;
    if args.len() > max_args(op) {
        return Err([op, ":bad-args"].concat());
    }
    let ctx = ctx.ok_or_else(|| [op, ":not-ready"].concat())?;
    // Only the ops that go through the launcher steps read the process facts; an uninstall never asks for them.
    let hosts = if STEP_OPS.contains(&op) {
        hosts()
    } else {
        LaunchHosts::default()
    };
    let steps = GamelibLaunchSteps::new((**ctx).clone(), hosts);
    gamelib_sideload::dispatch_sync_with_steps(op, args, ctx, &steps)
}

/// The sideload arms: one shared body for every op the shell calls in process, each caller naming its own op.
pub(crate) fn rpc_sideload_op(op: &'static str, args: &[Value]) -> Result<Value, String> {
    rpc_sideload_op_over(sideload_ctx(), op, args, launch_hosts)
}

// ---------------------------------------------------------------------------------------------------------------------
// The native `addNewApp` send (92.3-11).
// ---------------------------------------------------------------------------------------------------------------------

/// The once-per-boot line (D-53) the first `addNewApp` send logs when it ran: the channel name and nothing the game holds (T-92.3-34).
const ADD_NEW_APP_NOTE: &str = "addNewApp answered on the native path";

/// Whether `addNewApp` has logged its [`ADD_NEW_APP_NOTE`] line in this process.
static ADD_NEW_APP_NOTED: AtomicBool = AtomicBool::new(false);

/// One field check of a strict object: the value is the right type and within its bound.
pub(crate) type FieldCheck = fn(&Value) -> bool;

/// A string of at most `max` code points, which is what `z.string().max(max)` counts in zod 4 (a surrogate pair is one).
pub(crate) fn text_within(value: &Value, max: usize) -> bool {
    value
        .as_str()
        .is_some_and(|text| text.chars().count() <= max)
}

/// `str()` of the game-info schema: at most 4096 units.
pub(crate) fn short_text(value: &Value) -> bool {
    text_within(value, 4096)
}

/// `nonEmptyString()`: 1 to 4096 units.
pub(crate) fn non_empty_text(value: &Value) -> bool {
    short_text(value) && value.as_str().is_some_and(|text| !text.is_empty())
}

/// `prose()`: a store description, a changelog, a requirement text, at most 262144 units.
pub(crate) fn prose_text(value: &Value) -> bool {
    text_within(value, 262_144)
}

/// `artUrl()`: at most 65536 units.
pub(crate) fn art_url(value: &Value) -> bool {
    text_within(value, 65_536)
}

pub(crate) fn boolean(value: &Value) -> bool {
    value.is_boolean()
}

pub(crate) fn number(value: &Value) -> bool {
    value.is_number()
}

/// `z.array(str()).max(max)`.
fn texts_within(value: &Value, max: usize) -> bool {
    value
        .as_array()
        .is_some_and(|list| list.len() <= max && list.iter().all(short_text))
}

pub(crate) fn texts_4096(value: &Value) -> bool {
    texts_within(value, 4096)
}

fn texts_256(value: &Value) -> bool {
    texts_within(value, 256)
}

/// `z.enum(['32', '64', 'unknown'])`.
pub(crate) fn mac_arch(value: &Value) -> bool {
    matches!(value.as_str(), Some("32" | "64" | "unknown"))
}

/// `installPlatform`: every `InstallPlatform` member.
pub(crate) fn install_platform(value: &Value) -> bool {
    matches!(
        value.as_str(),
        Some(
            "Windows"
                | "Win32"
                | "Mac"
                | "Android"
                | "iOS"
                | "windows"
                | "osx"
                | "linux"
                | "Browser"
        )
    )
}

/// `z.strictObject(fields)`: an object with no key outside `fields`, every required key present, every present key passing its check.
/// An absent optional key passes; a `null` does not (zod's `.optional()` takes `undefined`, which JSON cannot carry).
pub(crate) fn strict_object(value: &Value, fields: &[(&str, bool, FieldCheck)]) -> bool {
    let Value::Object(members) = value else {
        return false;
    };
    members
        .keys()
        .all(|key| fields.iter().any(|(name, _, _)| name == key))
        && fields
            .iter()
            .all(|(name, required, check)| members.get(*name).map_or(!*required, check))
}

/// The per-language sizes of a manifest: `z.record(z.string(), z.strictObject({ download_size, disk_size }))`.
fn per_lang_size(value: &Value) -> bool {
    const SIZES: &[(&str, bool, FieldCheck)] =
        &[("download_size", true, number), ("disk_size", true, number)];
    value
        .as_object()
        .is_some_and(|sizes| sizes.values().all(|size| strict_object(size, SIZES)))
}

/// `manifestSchema`.
fn manifest(value: &Value) -> bool {
    const FIELDS: &[(&str, bool, FieldCheck)] = &[
        ("disk_size", true, number),
        ("download_size", true, number),
        ("app_name", true, short_text),
        ("languages", true, texts_4096),
        ("versionEtag", true, short_text),
        ("dependencies", true, texts_4096),
        ("perLangSize", true, per_lang_size),
    ];
    strict_object(value, FIELDS)
}

/// `installedInfoShape`, every key optional (the game's `install` is a `Partial<InstalledInfo>`). The Steam and GOG shapes
/// extend it (`downloads_native`).
pub(crate) const INSTALLED_INFO_FIELDS: &[(&str, bool, FieldCheck)] = &[
    ("manifest", false, manifest),
    ("executable", false, short_text),
    ("install_path", false, short_text),
    ("install_size", false, short_text),
    ("is_dlc", false, boolean),
    ("version", false, short_text),
    ("platform", false, install_platform),
    ("appName", false, short_text),
    ("language", false, short_text),
    ("branch", false, short_text),
];

fn installed_info(value: &Value) -> bool {
    strict_object(value, INSTALLED_INFO_FIELDS)
}

fn about(value: &Value) -> bool {
    const FIELDS: &[(&str, bool, FieldCheck)] = &[
        ("description", true, prose_text),
        ("shortDescription", true, prose_text),
    ];
    strict_object(value, FIELDS)
}

fn requirement(value: &Value) -> bool {
    const FIELDS: &[(&str, bool, FieldCheck)] = &[
        ("minimum", true, prose_text),
        ("recommended", true, prose_text),
        ("title", true, short_text),
    ];
    strict_object(value, FIELDS)
}

/// `z.array(reqsSchema).max(256)`.
fn requirements(value: &Value) -> bool {
    value
        .as_array()
        .is_some_and(|list| list.len() <= 256 && list.iter().all(requirement))
}

/// `extraInfoShape`. The Steam shape extends it (`downloads_native`).
pub(crate) const EXTRA_INFO_FIELDS: &[(&str, bool, FieldCheck)] = &[
    ("about", false, about),
    ("reqs", true, requirements),
    ("releaseDate", false, short_text),
    ("storeUrl", false, short_text),
    ("changelog", false, prose_text),
    ("genres", false, texts_256),
];

/// `extraInfoSchema`.
fn extra_info(value: &Value) -> bool {
    strict_object(value, EXTRA_INFO_FIELDS)
}

pub(crate) fn overrides(value: &Value) -> bool {
    const FIELDS: &[(&str, bool, FieldCheck)] = &[
        ("title", false, short_text),
        ("art_cover", false, art_url),
        ("art_square", false, art_url),
    ];
    strict_object(value, FIELDS)
}

/// `runner: z.literal('sideload')`.
fn sideload_runner(value: &Value) -> bool {
    value.as_str() == Some("sideload")
}

/// The `addNewApp` argument, as `sideloadGameInfoSchema` checked it (`gameInfoSchema.ts`): the strict sideload `GameInfo` the renderer
/// builds, every key typed and bounded, no key it does not name.
fn sideload_game_info(value: &Value) -> bool {
    const FIELDS: &[(&str, bool, FieldCheck)] = &[
        ("store_url", false, short_text),
        ("app_name", true, non_empty_text),
        ("art_cover", true, art_url),
        ("art_logo", false, art_url),
        ("art_background", false, art_url),
        ("art_icon", false, art_url),
        ("art_square", true, art_url),
        ("cloud_save_enabled", false, boolean),
        ("developer", false, short_text),
        ("extra", false, extra_info),
        ("folder_name", false, short_text),
        ("install", true, installed_info),
        ("is_installed", true, boolean),
        ("save_folder", false, short_text),
        ("title", true, short_text),
        ("canRunOffline", true, boolean),
        ("thirdPartyManagedApp", false, short_text),
        ("is_mac_native", false, boolean),
        ("mac_arch", false, mac_arch),
        ("is_linux_native", false, boolean),
        ("is_windows_native", false, boolean),
        ("metacritic_score", false, number),
        ("description", false, prose_text),
        ("version", false, short_text),
        ("overrides", false, overrides),
        ("runner", true, sideload_runner),
        ("browserUrl", false, short_text),
        ("customUserAgent", false, short_text),
        ("launchFullScreen", false, boolean),
    ];
    strict_object(value, FIELDS)
}

/// Validates the arguments of an `addNewApp` send, on the caller's thread: exactly one strict sideload game info. A rejection is the fixed
/// category and nothing the game holds (T-92.3-32): the send is dropped, logged by channel name only, and nothing runs.
pub(crate) fn parse_add_new_app(args: &[Value]) -> Result<SendPayload, &'static str> {
    match args {
        [game] if sideload_game_info(game) => Ok(SendPayload::AddNewApp(game.clone())),
        _ => Err("bad-args"),
    }
}

/// The text a failed add leaves in the log: the crate's own fixed word (`sideload_library:store-write`, `sideload_add_new_app:shutdown`)
/// or, for anything else, a fixed `failed`. The op's other failures are the text Node threw, which names a path (T-92.3-17).
fn add_failure_word(answer: &str) -> String {
    let fixed = answer.len() <= 64
        && answer.starts_with("sideload_")
        && answer
            .bytes()
            .all(|b| b.is_ascii_lowercase() || matches!(b, b'_' | b':' | b'-'));
    if fixed {
        answer.to_string()
    } else {
        "sideload_add_new_app:failed".to_string()
    }
}

/// The body of the native `addNewApp` send over a given context: runs the crate's `sideload_add_new_app` (store first, then the shortcuts,
/// 92.3-03) to the end on the calling thread, which is the `sideload` slice's one FIFO worker, so adds run in the order they were sent.
/// The worker holds the slice's shutdown registrant for each job, and the crate holds its own for the op. The answer is dropped, as a send
/// has no reply: the first add that ran logs the D-53 line, a failure is one fixed word (never a path, a title or the game) and an add
/// before the context is installed is `sideload_add_new_app:not-ready`.
fn add_new_app_over(
    ctx: Option<Arc<SideloadCtx>>,
    noted: &AtomicBool,
    game: Value,
) -> Result<(), String> {
    let ctx = ctx.ok_or_else(|| "sideload_add_new_app:not-ready".to_string())?;
    // The worker is a plain thread, so the runtime can be driven from it.
    match tauri::async_runtime::block_on(gamelib_sideload::dispatch(
        "sideload_add_new_app",
        &[game],
        &ctx,
    )) {
        Ok(_) => {
            if !noted.swap(true, Ordering::SeqCst) {
                ctx.log(Prefix::General, Level::Info, ADD_NEW_APP_NOTE);
            }
            Ok(())
        }
        Err(answer) => Err(add_failure_word(&answer)),
    }
}

/// The native `addNewApp` send (slice `sideload`, 92.3-11): adds a sideloaded game to the library on the slice's FIFO worker.
pub(crate) fn add_new_app(game: Value) -> Result<(), String> {
    add_new_app_over(sideload_ctx().cloned(), &ADD_NEW_APP_NOTED, game)
}

#[cfg(test)]
mod tests {
    use super::*;

    use gamelib_testutil::FakeHome;
    use serde_json::json;

    use crate::legendary_dispatch::tests::launch_over;

    /// A context built without a window, over a fake home.
    pub(crate) fn bare_ctx(home: &FakeHome) -> Arc<SideloadCtx> {
        Arc::new(build_ctx(launch_over(home.root()), Platform::Linux))
    }

    /// `rpc_sideload_op_over` with hosts that must not be asked for (an op that is refused before the context).
    fn rpc_without_hosts(
        ctx: Option<&Arc<SideloadCtx>>,
        op: &'static str,
        args: &[Value],
    ) -> Result<Value, String> {
        rpc_sideload_op_over(ctx, op, args, || panic!("{op} asked for the hosts"))
    }

    #[test]
    fn sideload_dispatch_stop_is_not_ready_before_install() {
        assert_eq!(
            rpc_without_hosts(None, "sideload_stop", &[json!("a")]).unwrap_err(),
            "sideload_stop:not-ready"
        );
        // The process-wide context is unset in a unit test: the production entry answers the same.
        assert_eq!(
            rpc_sideload_op("sideload_stop", &[json!("a")]).unwrap_err(),
            "sideload_stop:not-ready"
        );
    }

    #[test]
    fn sideload_dispatch_stop_over_an_installed_context_reaches_the_crate_and_answers_null() {
        let home = FakeHome::new("sideload-shell-stop-");
        let ctx = bare_ctx(&home);
        // An app the library lacks has no executable: nothing is touched and the answer is `null` (delta
        // `sideload-stop-unknown-app-is-a-no-op`). The hosts are the shell's own, built once the context is there.
        let answer = rpc_sideload_op_over(Some(&ctx), "sideload_stop", &[json!("a")], || {
            LaunchHosts::default()
        });
        assert_eq!(answer, Ok(Value::Null));
    }

    #[test]
    fn sideload_dispatch_bad_args_answer_the_fixed_text_before_and_after_install_and_never_echo() {
        let home = FakeHome::new("sideload-shell-badargs-");
        let installed = bare_ctx(&home);
        let secret = "SECRET-stop-argument-92";
        for ctx in [None, Some(&installed)] {
            for args in [
                vec![],
                vec![json!(1)],
                vec![json!({ "x": secret })],
                vec![json!("a"), json!(secret)],
            ] {
                let err = rpc_without_hosts(ctx, "sideload_stop", &args).unwrap_err();
                assert_eq!(err, "sideload_stop:bad-args");
                assert!(!err.contains(secret), "the answer echoed the input");
            }
            // An op with no generated decode is not an arm: refused with the same fixed text.
            let err = rpc_without_hosts(ctx, "sideload_not_an_arm", &[json!(secret)]).unwrap_err();
            assert_eq!(err, "sideload_not_an_arm:bad-args");
            assert!(!err.contains(secret));
        }
    }

    use std::sync::Mutex;

    use gamelib_safety::tri::Tri;

    /// What each stubbed dispatcher was called with, in order, by the name of the call.
    type Log = Arc<Mutex<Vec<(&'static str, Value)>>>;

    fn recording(log: &Log, name: &'static str, answer: Result<Value, String>) -> PortCall {
        let log = Arc::clone(log);
        Arc::new(move |args: &[Value]| {
            log.lock().unwrap().push((name, args[0].clone()));
            answer.clone()
        })
    }

    /// Every dispatcher call stubbed to answer `answer` (the safety calls get their own reply).
    fn stub_calls(log: &Log, answer: Result<Value, String>) -> PortCalls {
        let item = json!({ "id": "folder", "verdict": "yes", "reason": "ok", "isLink": false, "absent": false });
        let reply = json!({ "overall": "yes", "items": [item] });
        PortCalls {
            shortcuts_add: recording(log, "shortcuts_add", answer.clone()),
            shortcuts_remove: recording(log, "shortcuts_remove", answer.clone()),
            shortcuts_steam_remove: recording(log, "shortcuts_steam_remove", answer.clone()),
            recent_remove: recording(log, "recent_remove", answer),
            check_removal: recording(log, "check_removal", Ok(reply)),
            remove_tree: recording(
                log,
                "remove_tree",
                Ok(json!({ "overall": "yes", "items": [item], "outcome": "removed" })),
            ),
            steam_root: Arc::new(|| Some("/steam/root".to_string())),
        }
    }

    const APP: &str = "sideload-0001";

    /// The stored library entry of [`APP`], and a context whose ports call the stubs.
    fn seeded(home: &FakeHome, log: &Log, answer: Result<Value, String>) -> SideloadCtx {
        seeded_with(home, stub_calls(log, answer))
    }

    /// [`seeded`] over the dispatcher calls the caller built.
    fn seeded_with(home: &FakeHome, calls: PortCalls) -> SideloadCtx {
        let dir = home.root().join("userData").join("sideload_apps");
        std::fs::create_dir_all(&dir).unwrap();
        let entry = json!({
            "runner": "sideload", "app_name": APP, "title": "Oracle Sideload",
            "install": { "executable": "/g/game", "install_path": "/g", "platform": "linux", "is_dlc": false },
            "art_cover": "https://example.invalid/cover.png", "art_square": "https://example.invalid/square.png",
            "is_installed": true, "canRunOffline": true
        });
        std::fs::write(
            dir.join("library.json"),
            json!({ "games": [entry] }).to_string(),
        )
        .unwrap();
        build_ctx_with(launch_over(home.root()), Platform::Linux, calls)
    }

    fn game_of(call: &Value) -> &Value {
        &call["game"]
    }

    #[test]
    fn sideload_dispatch_add_shortcuts_builds_the_game_and_settings_from_the_stored_library() {
        let home = FakeHome::new("sideload-shell-add-");
        let log: Log = Arc::default();
        let ctx = seeded(&home, &log, Ok(json!({ "written": 1 })));
        assert_eq!(
            tauri::async_runtime::block_on(ctx.ports().add_shortcuts(APP)),
            Ok(())
        );
        let calls = log.lock().unwrap().clone();
        assert_eq!(calls.len(), 1, "one dispatcher call");
        let (name, arg) = &calls[0];
        assert_eq!(*name, "shortcuts_add");
        assert_eq!(
            game_of(arg),
            &json!({
                "appName": APP, "runner": "sideload", "title": "Oracle Sideload", "isDlc": false,
                "artSquare": "https://example.invalid/square.png", "artCover": "https://example.invalid/cover.png",
                "installPath": "/g", "executable": "/g/game", "canAddSteamShortcut": true
            })
        );
        // The three switches are off in a profile that stored nothing; the Steam path is the discovered root.
        assert_eq!(
            arg["settings"],
            json!({
                "addDesktopShortcuts": false, "addStartMenuShortcuts": false, "addSteamShortcuts": false,
                "defaultSteamPath": "/steam/root"
            })
        );
        assert_eq!(
            arg["notify"],
            json!(false),
            "the store manager's add shows nothing"
        );
        assert!(arg.get("fromMenu").is_none());
    }

    #[test]
    fn sideload_dispatch_the_remove_ports_send_the_typescripts_argument_shapes() {
        let home = FakeHome::new("sideload-shell-remove-");
        let log: Log = Arc::default();
        let ctx = seeded(&home, &log, Ok(Value::Null));
        let ports = ctx.ports();
        tauri::async_runtime::block_on(async {
            assert_eq!(ports.remove_shortcuts(APP).await, Ok(()));
            assert_eq!(ports.remove_steam_shortcut(APP).await, Ok(()));
            assert_eq!(ports.remove_recent(APP).await, Ok(()));
        });
        let calls = log.lock().unwrap().clone();
        let names: Vec<_> = calls.iter().map(|(name, _)| *name).collect();
        assert_eq!(
            names,
            [
                "shortcuts_remove",
                "shortcuts_steam_remove",
                "recent_remove"
            ]
        );
        // `removeShortcuts`: `{ game, notify: false }`, no settings.
        assert_eq!(calls[0].1["notify"], json!(false));
        assert!(calls[0].1.get("settings").is_none());
        assert_eq!(game_of(&calls[0].1)["appName"], json!(APP));
        // `removeNonSteamGame`: `{ game, settings }`, no notify.
        assert!(calls[1].1.get("notify").is_none());
        assert_eq!(
            calls[1].1["settings"]["defaultSteamPath"],
            json!("/steam/root")
        );
        assert_eq!(game_of(&calls[1].1)["title"], json!("Oracle Sideload"));
        // `removeRecentGame`: `{ appName }` to the recent-games dispatcher.
        assert_eq!(calls[2].1, json!({ "appName": APP }));
    }

    /// The Steam removal answers whether the game is gone from Steam (WR-15). An uninstall ignores a `false`:
    /// the files are already removed, and the op has raised its notification.
    #[test]
    fn sideload_dispatch_a_steam_shortcut_steam_kept_does_not_fail_the_uninstall() {
        let home = FakeHome::new("sideload-shell-kept-");
        let log: Log = Arc::default();
        let ctx = seeded(&home, &log, Ok(json!(false)));
        assert_eq!(
            tauri::async_runtime::block_on(ctx.ports().remove_steam_shortcut(APP)),
            Ok(())
        );
        let calls = log.lock().unwrap().clone();
        assert_eq!(calls.len(), 1, "one dispatcher call");
        assert_eq!(calls[0].0, "shortcuts_steam_remove");
    }

    #[test]
    fn sideload_dispatch_a_game_the_library_lacks_is_the_empty_title_sentinel_the_ops_refuse() {
        let home = FakeHome::new("sideload-shell-sentinel-");
        let log: Log = Arc::default();
        let ctx = build_ctx_with(
            launch_over(home.root()),
            Platform::Linux,
            stub_calls(&log, Ok(Value::Null)),
        );
        tauri::async_runtime::block_on(ctx.ports().remove_shortcuts("gone")).unwrap();
        let calls = log.lock().unwrap().clone();
        assert_eq!(
            game_of(&calls[0].1),
            &json!({
                "appName": "gone", "runner": "sideload", "title": "", "isDlc": false,
                "canAddSteamShortcut": false
            })
        );
    }

    #[test]
    fn sideload_dispatch_a_failed_port_answers_a_fixed_word_never_the_dispatchers_text() {
        let home = FakeHome::new("sideload-shell-words-");
        let secret = "/SECRET/path/with/a/name";
        let log: Log = Arc::default();
        let ctx = seeded(
            &home,
            &log,
            Err(format!("Could not write shortcuts: {secret}")),
        );
        let ports = ctx.ports();
        let answers = tauri::async_runtime::block_on(async {
            [
                ports.add_shortcuts(APP).await,
                ports.remove_shortcuts(APP).await,
                ports.remove_steam_shortcut(APP).await,
                ports.remove_recent(APP).await,
            ]
        });
        assert_eq!(
            answers,
            [
                Err("shortcuts-failed".to_string()),
                Err("shortcuts-failed".to_string()),
                Err("steam-shortcut-failed".to_string()),
                Err("recent-games-failed".to_string()),
            ]
        );
        // A dispatcher that is not installed yet is `unavailable`, the word the crate's own default answers.
        let log: Log = Arc::default();
        let ctx = seeded(&home, &log, Err("shortcuts_add:not-ready".to_string()));
        assert_eq!(
            tauri::async_runtime::block_on(ctx.ports().add_shortcuts(APP)),
            Err("unavailable".to_string())
        );
    }

    fn removal_request() -> Request {
        serde_json::from_value(json!({
            "targets": [{ "id": "folder", "path": "/g", "kind": "sideload-folder", "executable": "game" }],
            "knownInstalls": [{ "key": "gog:1", "path": "/other" }],
            "selfKey": "sideload:sideload-0001",
            "protectedRoots": ["/protected"]
        }))
        .unwrap()
    }

    #[test]
    fn sideload_dispatch_check_removal_forwards_the_request_and_returns_the_reply_unchanged() {
        let home = FakeHome::new("sideload-shell-check-");
        let log: Log = Arc::default();
        let ctx = seeded(&home, &log, Ok(Value::Null));
        let request = removal_request();
        let reply = tauri::async_runtime::block_on(ctx.ports().check_removal(&request)).unwrap();
        assert_eq!(reply.overall, Tri::Yes);
        let calls = log.lock().unwrap().clone();
        assert_eq!(calls.len(), 1);
        assert_eq!(calls[0].0, "check_removal");
        assert_eq!(calls[0].1, serde_json::to_value(&request).unwrap());
    }

    #[test]
    fn sideload_dispatch_remove_tree_runs_only_through_the_safety_dispatcher() {
        let home = FakeHome::new("sideload-shell-tree-");
        let log: Log = Arc::default();
        let ctx = seeded(&home, &log, Ok(Value::Null));
        let request = removal_request();
        let reply = tauri::async_runtime::block_on(ctx.ports().remove_tree(&request)).unwrap();
        assert_eq!(reply.outcome, gamelib_safety::wire::Outcome::Removed);
        let calls = log.lock().unwrap().clone();
        let names: Vec<_> = calls.iter().map(|(name, _)| *name).collect();
        assert_eq!(
            names,
            ["remove_tree"],
            "no other call, and no check of the port's own"
        );
        assert_eq!(calls[0].1, serde_json::to_value(&request).unwrap());
        // A safety dispatcher that fails is a fixed word, not its text.
        let failing = PortCalls {
            remove_tree: Arc::new(|_: &[Value]| Err("safety_remove_tree:/SECRET".to_string())),
            ..stub_calls(&log, Ok(Value::Null))
        };
        let ctx = build_ctx_with(launch_over(home.root()), Platform::Linux, failing);
        assert_eq!(
            tauri::async_runtime::block_on(ctx.ports().remove_tree(&request)).unwrap_err(),
            "rust-invoke-failed"
        );
    }

    #[test]
    fn sideload_dispatch_the_serialized_request_passes_the_real_safety_decode_and_its_reply_reads_back(
    ) {
        // The shell's own `safety_check_removal` over a folder in the fake home: read-only, so nothing is touched. Holds that
        // the crate's `Request` is accepted by the generated strict decode and the answer is the crate's `Reply`.
        let home = FakeHome::new("sideload-shell-realcheck-");
        let folder = home.root().join("Games").join("Oracle");
        std::fs::create_dir_all(&folder).unwrap();
        let request: Request = serde_json::from_value(json!({
            "targets": [{ "id": "folder", "path": folder.to_string_lossy(), "kind": "sideload-folder",
                          "executable": "game" }],
            "knownInstalls": [],
            "protectedRoots": []
        }))
        .unwrap();
        let calls = PortCalls::shell();
        let ctx = build_ctx_with(launch_over(home.root()), Platform::Linux, calls);
        let reply = tauri::async_runtime::block_on(ctx.ports().check_removal(&request)).unwrap();
        assert_eq!(reply.items.len(), 1, "one verdict for the one target");
    }

    /// The names of the stubbed dispatcher calls so far.
    fn names(log: &Log) -> Vec<&'static str> {
        log.lock().unwrap().iter().map(|(name, _)| *name).collect()
    }

    fn uninstall(ctx: &Arc<SideloadCtx>, request: Value) -> Result<Value, String> {
        rpc_sideload_op_over(Some(ctx), "sideload_uninstall", &[request], || {
            panic!("an uninstall takes no host")
        })
    }

    #[test]
    fn sideload_dispatch_uninstall_keeping_the_files_runs_the_three_bookkeeping_ports_after_the_entry_leaves(
    ) {
        let home = FakeHome::new("sideload-shell-uninstall-keep-");
        let log: Log = Arc::default();
        let ctx = Arc::new(seeded(&home, &log, Ok(Value::Null)));
        let answer = uninstall(&ctx, json!({ "appName": APP })).unwrap();
        assert_eq!(answer["stderr"], json!(""));
        assert!(answer.get("refused").is_none_or(|v| v == &json!(false)));
        // Recent games, shortcuts, then the Steam shortcut: the crate's order, each through the shell's dispatcher, and the entry is
        // still in the library when they read it (92.3-13 fixed the TypeScript quirk that ran them after it left): the game they are
        // told about is the entry's own, with its title.
        assert_eq!(
            names(&log),
            [
                "recent_remove",
                "shortcuts_remove",
                "shortcuts_steam_remove"
            ]
        );
        let calls = log.lock().unwrap().clone();
        assert_eq!(game_of(&calls[1].1)["title"], json!("Oracle Sideload"));
        assert_eq!(game_of(&calls[2].1)["title"], json!("Oracle Sideload"));
        let library = std::fs::read_to_string(
            home.root()
                .join("userData")
                .join("sideload_apps")
                .join("library.json"),
        )
        .unwrap();
        assert!(!library.contains(APP), "the entry left the library");
    }

    #[test]
    fn sideload_dispatch_uninstall_with_files_checks_twice_and_removes_only_through_the_safety_port(
    ) {
        let home = FakeHome::new("sideload-shell-uninstall-files-");
        let log: Log = Arc::default();
        let ctx = Arc::new(seeded(&home, &log, Ok(Value::Null)));
        let request = json!({ "appName": APP, "deleteFiles": true, "knownInstalls": [], "protectedRoots": [] });
        let answer = uninstall(&ctx, request).unwrap();
        assert_eq!(answer["stderr"], json!(""));
        assert_eq!(
            names(&log),
            [
                "check_removal",
                "check_removal",
                "remove_tree",
                "recent_remove",
                "shortcuts_remove",
                "shortcuts_steam_remove"
            ],
            "check, check again, then the one removal"
        );
        let calls = log.lock().unwrap().clone();
        let target = &calls[2].1["targets"][0];
        assert_eq!(target["kind"], json!("sideload-folder"));
        assert_eq!(target["path"], json!("/g"));
        assert_eq!(target["executable"], json!("game"));
    }

    #[test]
    fn sideload_dispatch_uninstall_with_a_census_that_could_not_be_read_refuses_before_any_removal()
    {
        let home = FakeHome::new("sideload-shell-uninstall-census-");
        let log: Log = Arc::default();
        // The safety guard answers `unknown` for a missing census; the stub stands in for it.
        let mut calls = stub_calls(&log, Ok(Value::Null));
        calls.check_removal = recording(
            &log,
            "check_removal",
            Ok(
                json!({ "overall": "unknown", "items": [{ "id": "folder", "verdict": "unknown", "reason": "known-installs-unreadable", "isLink": false, "absent": false }] }),
            ),
        );
        let ctx = Arc::new(seeded_with(&home, calls));
        let answer = uninstall(
            &ctx,
            json!({ "appName": APP, "deleteFiles": true, "knownInstalls": null }),
        )
        .unwrap();
        assert_eq!(answer["refused"], json!(true));
        assert_eq!(
            names(&log),
            ["check_removal"],
            "refused: nothing was removed and no bookkeeping ran"
        );
    }

    #[test]
    fn sideload_dispatch_uninstall_bad_args_never_echo() {
        let home = FakeHome::new("sideload-shell-uninstall-bad-");
        let installed = bare_ctx(&home);
        let secret = "SECRET-uninstall-argument-92";
        for ctx in [None, Some(&installed)] {
            for args in [
                vec![],
                vec![json!(secret)],
                vec![json!({ "appName": 1 })],
                vec![json!({ "appName": "a" }), json!(secret)],
            ] {
                let err = rpc_without_hosts(ctx, "sideload_uninstall", &args).unwrap_err();
                assert_eq!(err, "sideload_uninstall:bad-args");
                assert!(!err.contains(secret));
            }
        }
        // The generated decode does not refuse an unknown key, and `knownTitles` is opaque to it (a key-to-title map); the crate decodes
        // both strictly, once the context is there.
        for arg in [
            json!({ "appName": "a", "x": secret }),
            json!({ "appName": "a", "knownTitles": { "k": 1 } }),
        ] {
            let err =
                rpc_without_hosts(Some(&installed), "sideload_uninstall", &[arg]).unwrap_err();
            assert_eq!(err, "sideload_uninstall:bad-args");
            assert!(!err.contains(secret));
        }
        assert_eq!(
            rpc_without_hosts(None, "sideload_uninstall", &[json!({ "appName": "a" })])
                .unwrap_err(),
            "sideload_uninstall:not-ready"
        );
    }

    #[test]
    fn sideload_dispatch_deletes_nothing_itself() {
        // T-92.3-15: the production half of this file holds no file or directory deletion; the only removal is the safety dispatcher's.
        let source = include_str!("sideload_dispatch.rs");
        let production = source
            .split("#[cfg(test)]")
            .next()
            .expect("the file has a production half");
        for needle in ["remove_dir", "remove_file", "fs::remove", "rmdir", "unlink"] {
            assert!(!production.contains(needle), "{needle}");
        }
        assert!(production.contains("safety_dispatch::rpc_safety_remove_tree"));
        assert!(production.contains("safety_dispatch::rpc_safety_check_removal"));
    }

    #[test]
    fn sideload_dispatch_the_shortcut_settings_read_the_switches_as_javascript_truthiness() {
        let stored = json!({
            "addDesktopShortcuts": true, "addStartMenuShortcuts": 0, "addSteamShortcuts": "yes",
            "defaultSteamPath": "/s"
        });
        assert_eq!(
            shortcut_settings(stored.as_object().unwrap()),
            json!({
                "addDesktopShortcuts": true, "addStartMenuShortcuts": false,
                "addSteamShortcuts": true, "defaultSteamPath": "/s"
            })
        );
        assert_eq!(
            shortcut_settings(&serde_json::Map::new()),
            json!({ "addDesktopShortcuts": false, "addStartMenuShortcuts": false, "addSteamShortcuts": false })
        );
    }

    #[test]
    fn sideload_dispatch_the_production_hosts_read_back_as_the_crates_own_shapes() {
        // `launch_hosts` falls back to an empty fact on a parse failure; this holds that the shell's own JSON never takes it.
        assert!(
            serde_json::from_value::<gamelib_launch::runner::call_runner::RunnerHost>(
                launch_dispatch::runner_host()
            )
            .is_ok()
        );
        assert!(
            serde_json::from_value::<gamelib_launch::prepare::launch::PrepareHost>(
                launch_dispatch::prepare_host()
            )
            .is_ok()
        );
        let hosts = launch_hosts();
        assert!(
            !hosts.runner.env.is_empty(),
            "the process environment is the runner's"
        );
    }

    /// The smallest sideload game info the strict schema admits (the manifest's first valid vector).
    fn valid_game() -> Value {
        json!({
            "runner": "sideload", "app_name": "abc", "title": "A Game", "art_cover": "", "art_square": "",
            "install": {}, "is_installed": true, "canRunOffline": true
        })
    }

    #[test]
    fn sideload_dispatch_add_new_app_accepts_exactly_one_strict_game_info() {
        let full = json!({
            "runner": "sideload", "app_name": "abc", "title": "A Game", "art_cover": "https://x.invalid/c.png",
            "art_square": "https://x.invalid/s.png", "is_installed": true, "canRunOffline": false,
            "install": { "executable": "/g/game", "platform": "linux", "is_dlc": false, "install_path": "/g" },
            "folder_name": "/g", "mac_arch": "64", "browserUrl": "https://x.invalid",
            "extra": { "reqs": [{ "minimum": "a", "recommended": "b", "title": "c" }], "genres": ["x"] },
            "overrides": { "title": "T" }
        });
        for game in [valid_game(), full] {
            let payload = parse_add_new_app(std::slice::from_ref(&game)).unwrap();
            assert!(matches!(payload, SendPayload::AddNewApp(held) if held == game));
        }
    }

    #[test]
    fn sideload_dispatch_add_new_app_refuses_a_bad_payload_with_one_fixed_word_and_never_echoes() {
        let secret = "SECRET-add-new-app-92";
        let with = |key: &str, value: Value| {
            let mut game = valid_game();
            game[key] = value;
            game
        };
        let without = |key: &str| {
            let mut game = valid_game();
            game.as_object_mut().unwrap().remove(key);
            game
        };
        let mut bad: Vec<Vec<Value>> = vec![
            vec![],
            vec![valid_game(), valid_game()],
            vec![json!(secret)],
            vec![json!([secret])],
            vec![Value::Null],
            vec![with("stray", json!(secret))],
            vec![with("runner", json!("gog"))],
            vec![with("app_name", json!(""))],
            vec![with("app_name", json!("a".repeat(4097)))],
            vec![with("title", json!(1))],
            vec![with("is_installed", json!(secret))],
            vec![with("mac_arch", json!(secret))],
            vec![with("install", json!({ "platform": secret }))],
            vec![with("install", json!({ "stray": secret }))],
            vec![with("extra", json!({ "reqs": [{ "minimum": "a" }] }))],
            vec![with("overrides", json!({ "title": null }))],
            vec![with("version", Value::Null)],
        ];
        for key in [
            "runner",
            "app_name",
            "title",
            "art_cover",
            "art_square",
            "install",
            "is_installed",
            "canRunOffline",
        ] {
            bad.push(vec![without(key)]);
        }
        for args in bad {
            assert_eq!(parse_add_new_app(&args).err(), Some("bad-args"), "{args:?}");
        }
    }

    #[test]
    fn sideload_dispatch_add_new_app_before_the_context_is_installed_is_not_ready_and_does_not_note(
    ) {
        let noted = AtomicBool::new(false);
        assert_eq!(
            add_new_app_over(None, &noted, valid_game()).unwrap_err(),
            "sideload_add_new_app:not-ready"
        );
        assert!(!noted.load(Ordering::SeqCst));
        // The process-wide context is unset in a unit test: the production entry answers the same.
        assert_eq!(
            add_new_app(valid_game()).unwrap_err(),
            "sideload_add_new_app:not-ready"
        );
    }

    #[test]
    fn sideload_dispatch_add_new_app_stores_the_game_adds_its_shortcuts_once_and_notes_once_per_boot(
    ) {
        let home = FakeHome::new("sideload-shell-add-new-app-");
        let log: Log = Arc::new(Mutex::new(Vec::new()));
        let ctx = Arc::new(seeded(&home, &log, Ok(Value::Null)));
        let noted = AtomicBool::new(false);
        let mut first = valid_game();
        first["app_name"] = json!("added-0001");
        add_new_app_over(Some(Arc::clone(&ctx)), &noted, first).unwrap();
        assert!(
            noted.load(Ordering::SeqCst),
            "the first add that ran sets the once-per-boot flag"
        );
        let stored = std::fs::read_to_string(
            home.root()
                .join("userData")
                .join("sideload_apps")
                .join("library.json"),
        )
        .unwrap();
        assert!(
            stored.contains("added-0001"),
            "the game is stored: {stored}"
        );
        assert!(stored.contains(APP), "the seeded game is kept");
        assert_eq!(
            names(&log),
            vec!["shortcuts_add"],
            "a new game adds its shortcuts once, after the store"
        );
        // A second add runs the op again and keeps the flag set (the line is logged once, by the swap).
        let mut second = valid_game();
        second["app_name"] = json!("added-0002");
        add_new_app_over(Some(ctx), &noted, second).unwrap();
        assert_eq!(names(&log), vec!["shortcuts_add", "shortcuts_add"]);
        assert!(noted.load(Ordering::SeqCst));
    }

    #[test]
    fn sideload_dispatch_add_new_app_a_failure_is_one_fixed_word_never_the_text_the_op_threw() {
        let secret = "/srv/oracle/secret/path";
        for (thrown, word) in [
            (
                "sideload_library:store-write",
                "sideload_library:store-write",
            ),
            (
                "sideload_add_new_app:shutdown",
                "sideload_add_new_app:shutdown",
            ),
            (secret, "sideload_add_new_app:failed"),
            (
                "ENOENT: no such file, open '/g/x'",
                "sideload_add_new_app:failed",
            ),
            ("Sideload_Upper", "sideload_add_new_app:failed"),
            ("", "sideload_add_new_app:failed"),
            (&"sideload_".repeat(20), "sideload_add_new_app:failed"),
        ] {
            assert_eq!(add_failure_word(thrown), word, "{thrown}");
        }
    }
}
