//! The app-shell pass-through channels the Rust native router answers itself (Phase 98, 98-01, D-01):
//! the clipboard read and write, the CPU count and the macOS App Management status and settings link.
//!
//! One pure function per channel; the router in `native_router.rs` is glue only. A handler that needs
//! the app (the clipboard plugin) reaches it only through [`NativeHost::app_call`] with a closed
//! [`AppOp`] (T-98-01), so the tests here run against a recording fake and need no `AppHandle`.
//!
//! D-07: the Rust positional args type is the schema authority for a native channel. Its shape is
//! described, and its accept/reject vectors are pinned, in
//! `src/common/types/ipc/nativeChannels.json`.
//!
//! Logging (T-98-03): the fixed channel-name line only. No clipboard text, path or renderer value is
//! ever logged.

use crate::app_lifecycle::RelaunchLatch;
use crate::engine_dispatch;
use crate::launch_dispatch::launch_ctx;
use crate::native_handlers::open_external_url;
use crate::native_router::{
    invalid_args, on_plain_thread, AppOp, NativeCtx, NativeFuture, NativeHost, SendPayload,
};
use crate::steambridge_dispatch;
use crate::wake_lock::{
    wake_lock_start_shared, wake_lock_stop, WAKE_LOCK_KIND_DISPLAY, WAKE_LOCK_KIND_SYSTEM,
};
use gamelib_log::{Level, Prefix};
use serde_json::{json, Value};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;

/// D-53: the line logged, once per boot, the first time a channel answers on the native path, so the app log shows the answer came
/// from Rust and not the sidecar. The text is fixed: the channel name and nothing the answer holds.
const CLIPBOARD_READ_TEXT_NOTE: &str = "clipboardReadText answered on the native path";

const GET_MAX_CPUS_NOTE: &str = "getMaxCpus answered on the native path";
const GET_APP_MANAGEMENT_STATUS_NOTE: &str = "getAppManagementStatus answered on the native path";
const OPEN_DIALOG_NOTE: &str = "openDialog answered on the native path";
const GET_LOGIN_BACKGROUND_NOTE: &str = "getLoginBackground answered on the native path";
const GET_CURRENT_CHANGELOG_NOTE: &str = "getCurrentChangelog answered on the native path";
const GET_LATEST_RELEASES_NOTE: &str = "getLatestReleases answered on the native path";

/// Whether each channel has logged its note line in this process.
static CLIPBOARD_READ_TEXT_NOTED: AtomicBool = AtomicBool::new(false);
static OPEN_LOGIN_PAGE_NOTED: AtomicBool = AtomicBool::new(false);
static OPEN_KOFI_PAGE_NOTED: AtomicBool = AtomicBool::new(false);
static OPEN_WINE_PREFIX_FAQ_NOTED: AtomicBool = AtomicBool::new(false);
static OPEN_SID_INFO_PAGE_NOTED: AtomicBool = AtomicBool::new(false);
static GET_MAX_CPUS_NOTED: AtomicBool = AtomicBool::new(false);
static GET_APP_MANAGEMENT_STATUS_NOTED: AtomicBool = AtomicBool::new(false);
static OPEN_DIALOG_NOTED: AtomicBool = AtomicBool::new(false);
static GET_LOGIN_BACKGROUND_NOTED: AtomicBool = AtomicBool::new(false);
static GET_CURRENT_CHANGELOG_NOTED: AtomicBool = AtomicBool::new(false);
static GET_LATEST_RELEASES_NOTED: AtomicBool = AtomicBool::new(false);

/// The longest `clipboardWriteText` argument, in UTF-16 code units. The sidecar's zod `.max(1_000_000)` counted string length,
/// which is UTF-16 code units, so the cap is measured the same way here (a DoS bound; an empty string is a valid write).
pub(crate) const CLIPBOARD_WRITE_TEXT_MAX_UTF16: usize = 1_000_000;

/// The one URL `openAppManagementSettings` ever opens (quick 261026-b9r, T-b9r-02): the macOS System Settings pane for App
/// Management. It is also on the exact-URL allow-list in `relay_commands.rs`. The renderer supplies no part of it.
pub(crate) const APP_MANAGEMENT_SETTINGS_URL: &str =
    "x-apple.systempreferences:com.apple.preference.security?Privacy_AppBundles";

/// The four fixed pages (`constants/urls.ts`, deleted with the TS handlers in 98-05). The renderer supplies no part of any of them.
/// `openLoginPage`: the Epic sign-in page.
pub(crate) const EPIC_LOGIN_URL: &str = "https://legendary.gl/epiclogin";
/// `openKofiPage`.
pub(crate) const KOFI_PAGE_URL: &str = "https://ko-fi.com/gamelib";
/// `openWinePrefixFAQ`.
pub(crate) const WINEPREFIX_FAQ_URL: &str = "https://wiki.winehq.org/FAQ#Wineprefixes";
/// `openSidInfoPage`: intentionally the Heroic wiki's Epic alternative-login how-to (GameLib has no page of its own for it).
pub(crate) const SID_INFO_URL: &str =
    "https://github.com/Heroic-Games-Launcher/HeroicGamesLauncher/wiki/How-To:-Epic-Alternative-Login";

/// The longest `notify` title and body, in UTF-16 code units (the sidecar's zod `.max(512)` and `.max(8192)` counted string length).
pub(crate) const NOTIFY_TITLE_MAX_UTF16: usize = 512;
pub(crate) const NOTIFY_BODY_MAX_UTF16: usize = 8192;

/// The prefix of the `notification_show` rejection when macOS notification authorization is denied
/// (`notification_backend::authorization_gate`, mirrored by `RUST_NOTIFICATION_AUTH_DENIED_PREFIX` in `sidecarTransport.ts`).
const NOTIFICATION_AUTH_DENIED_PREFIX: &str = "notification:authorization-denied";

/// Whether a permission denial has already been logged in this process: a denial persists until the user changes it in System
/// Settings, so only the first one per boot is logged (the host notifications service held this flag in TS).
static NOTIFY_AUTH_DENIED_REPORTED: AtomicBool = AtomicBool::new(false);

/// The renderer's held wake-lock ids (`lock` / `unlock`): at most one of each kind, in app-shell state.
static HELD_WAKE_LOCKS: Mutex<HeldWakeLocks> = Mutex::new(HeldWakeLocks {
    power: None,
    display: None,
});

/// The file the App Management probe writes and removes, directly inside the CrossOver bundle's `Contents` directory.
const APP_MANAGEMENT_PROBE_NAME: &str = ".gamelib-appmgmt-probe";

/// The OS error code of `EPERM` on macOS and Linux (the only platforms the probe runs on): macOS's App Management gate
/// answers it. `io::ErrorKind::PermissionDenied` cannot tell it from `EACCES` (POSIX ownership, for example a root-owned
/// bundle), which is `unknown`, never `denied`.
const EPERM: i32 = 1;

/// Logs `line` at Info under the general prefix the first time `noted` is claimed. A shell with no
/// installed launch path logs nothing and leaves `noted` unclaimed.
fn note_first_answer(noted: &AtomicBool, line: &str) {
    if let Some(launch) = launch_ctx() {
        if !noted.swap(true, Ordering::SeqCst) {
            launch.log_sink.general(Prefix::General, Level::Info, line);
        }
    }
}

/// A channel that takes no argument.
fn parse_no_args(channel: &'static str, args: &[Value]) -> Result<(), String> {
    if args.is_empty() {
        Ok(())
    } else {
        Err(invalid_args(channel, &["(args)"], &["too_big"]))
    }
}

/// Logs one fixed line under the backend prefix through the installed launch path; a shell with none logs nothing.
fn log_backend(level: Level, line: &str) {
    if let Some(launch) = launch_ctx() {
        launch.log_sink.general(Prefix::Backend, level, line);
    }
}

/// What `clipboardReadText` answers for the host's reply: the text, or `""` for a read that failed
/// and for any answer that is not a string. The renderer consumes the value directly (the sign-in
/// dialog's paste), so a failure must never reject.
fn clipboard_text_of(read: Result<Result<Value, String>, String>) -> String {
    match read {
        Ok(Ok(Value::String(text))) => text,
        _ => String::new(),
    }
}

/// The body of `clipboardReadText` over a given host: no argument, then the host's clipboard read on
/// the blocking pool (the plugin's `read_text` must not run on the main thread). Never rejects once
/// the args are valid.
async fn clipboard_read_over(host: Arc<dyn NativeHost>, args: Vec<Value>) -> Result<Value, String> {
    parse_no_args("clipboardReadText", &args)?;
    let read = tauri::async_runtime::spawn_blocking(move || {
        host.app_call(AppOp::ClipboardRead, Vec::new())
    })
    .await
    .map_err(|e| e.to_string());
    Ok(Value::String(clipboard_text_of(read)))
}

/// `clipboardReadText` (invoke, slice `app-shell`): the OS clipboard's text, `""` when it cannot be read.
pub(crate) fn clipboard_read_text(ctx: Arc<NativeCtx>, args: Vec<Value>) -> NativeFuture {
    let host = Arc::clone(&ctx.host);
    Box::pin(async move {
        let answer = clipboard_read_over(host, args).await;
        if answer.is_ok() {
            note_first_answer(&CLIPBOARD_READ_TEXT_NOTED, CLIPBOARD_READ_TEXT_NOTE);
        }
        answer
    })
}

/// Positional args of `clipboardWriteText`: exactly one string. A one-element tuple reads only a one-element array, so a missing or
/// extra element, and a non-string, are rejected by serde.
type ClipboardWriteTextArgs = (String,);

/// Validate the args of a `clipboardWriteText` send: one string of at most 1,000,000 UTF-16 units (the empty string is valid). The
/// `Err` is a fixed category literal and never the text.
pub(crate) fn parse_clipboard_write_text(args: &[Value]) -> Result<SendPayload, &'static str> {
    let (text,) = serde_json::from_value::<ClipboardWriteTextArgs>(Value::Array(args.to_vec()))
        .map_err(|_| "bad-args")?;
    if text.encode_utf16().count() > CLIPBOARD_WRITE_TEXT_MAX_UTF16 {
        return Err("too-long");
    }
    Ok(SendPayload::ClipboardWrite(text))
}

/// `clipboardWriteText` (send job, slice `app-shell`): the host's clipboard write, on the slice worker (never the main thread). A
/// failure is one fixed line from the worker: the plugin's error text is dropped, so the clipboard text can never reach a log.
pub(crate) fn run_clipboard_write_text(
    host: &Arc<dyn NativeHost>,
    text: String,
) -> Result<(), String> {
    host.app_call(AppOp::ClipboardWrite, vec![Value::String(text)])
        .map(|_| ())
        .map_err(|_| "clipboardWriteText: the write failed".to_string())
}

/// Validate the args of an `openAppManagementSettings` send: none.
pub(crate) fn parse_open_app_management_settings(
    args: &[Value],
) -> Result<SendPayload, &'static str> {
    if args.is_empty() {
        Ok(SendPayload::OpenAppManagementSettings)
    } else {
        Err("too_big")
    }
}

/// The fixed pages the renderer opens by name (98-05): each channel takes no argument, so no URL ever comes from the renderer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum FixedPage {
    /// `openLoginPage`.
    EpicLogin,
    /// `openKofiPage`.
    Kofi,
    /// `openWinePrefixFAQ`.
    WinePrefixFaq,
    /// `openSidInfoPage`.
    SidInfo,
}

impl FixedPage {
    fn url(self) -> &'static str {
        match self {
            FixedPage::EpicLogin => EPIC_LOGIN_URL,
            FixedPage::Kofi => KOFI_PAGE_URL,
            FixedPage::WinePrefixFaq => WINEPREFIX_FAQ_URL,
            FixedPage::SidInfo => SID_INFO_URL,
        }
    }

    fn channel(self) -> &'static str {
        match self {
            FixedPage::EpicLogin => "openLoginPage",
            FixedPage::Kofi => "openKofiPage",
            FixedPage::WinePrefixFaq => "openWinePrefixFAQ",
            FixedPage::SidInfo => "openSidInfoPage",
        }
    }

    fn noted(self) -> &'static AtomicBool {
        match self {
            FixedPage::EpicLogin => &OPEN_LOGIN_PAGE_NOTED,
            FixedPage::Kofi => &OPEN_KOFI_PAGE_NOTED,
            FixedPage::WinePrefixFaq => &OPEN_WINE_PREFIX_FAQ_NOTED,
            FixedPage::SidInfo => &OPEN_SID_INFO_PAGE_NOTED,
        }
    }
}

/// Validate the args of a fixed-page send: none.
fn parse_fixed_page(page: FixedPage, args: &[Value]) -> Result<SendPayload, &'static str> {
    if args.is_empty() {
        Ok(SendPayload::OpenFixedPage(page))
    } else {
        Err("too_big")
    }
}

/// Validate the args of an `openLoginPage` send: none.
pub(crate) fn parse_open_login_page(args: &[Value]) -> Result<SendPayload, &'static str> {
    parse_fixed_page(FixedPage::EpicLogin, args)
}

/// Validate the args of an `openKofiPage` send: none.
pub(crate) fn parse_open_kofi_page(args: &[Value]) -> Result<SendPayload, &'static str> {
    parse_fixed_page(FixedPage::Kofi, args)
}

/// Validate the args of an `openWinePrefixFAQ` send: none.
pub(crate) fn parse_open_wine_prefix_faq(args: &[Value]) -> Result<SendPayload, &'static str> {
    parse_fixed_page(FixedPage::WinePrefixFaq, args)
}

/// Validate the args of an `openSidInfoPage` send: none.
pub(crate) fn parse_open_sid_info_page(args: &[Value]) -> Result<SendPayload, &'static str> {
    parse_fixed_page(FixedPage::SidInfo, args)
}

/// A fixed-page send (send job, slice `app-shell`): hands the page's URL to the host's opener on its own short-lived thread, as
/// `openExternalUrl` does, and logs the native-path line once per boot. The URL is a constant of this file.
pub(crate) fn run_open_fixed_page(
    host: &Arc<dyn NativeHost>,
    page: FixedPage,
) -> Result<(), String> {
    note_first_answer(
        page.noted(),
        &format!("{} answered on the native path", page.channel()),
    );
    open_external_url(host, page.url().to_string())
}

/// The one object arg of `notify`: both strings required, an unknown key refused (the sidecar's `z.strictObject`).
#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct NotifyOptions {
    title: String,
    body: String,
}

/// Positional args of `notify`: exactly one options object. A one-element tuple reads only a one-element array.
type NotifyArgs = (NotifyOptions,);

/// Validate the args of a `notify` send: one `{ title, body }` object, title at most 512 and body at most 8192 UTF-16 units. The `Err`
/// is a fixed category literal and never the text.
pub(crate) fn parse_notify(args: &[Value]) -> Result<SendPayload, &'static str> {
    let (options,) = serde_json::from_value::<NotifyArgs>(Value::Array(args.to_vec()))
        .map_err(|_| "bad-args")?;
    if options.title.encode_utf16().count() > NOTIFY_TITLE_MAX_UTF16
        || options.body.encode_utf16().count() > NOTIFY_BODY_MAX_UTF16
    {
        return Err("too-long");
    }
    Ok(SendPayload::Notify {
        title: options.title,
        body: options.body,
    })
}

/// What a log line says about the `UserNotifications` presentation settings the backend label carries (`auth=..;alert=..;style=..`):
/// acceptance by `UserNotifications` is not proof a banner was shown, so the settings that decide that travel with the label.
/// `quiet` is true when macOS will not show a banner for them.
fn describe_user_notifications_settings(fields: &[&str]) -> (String, bool) {
    let find = |key: &str| {
        fields
            .iter()
            .filter_map(|field| field.split_once('='))
            .rev()
            .find(|(name, _)| !name.is_empty() && *name == key)
            .map(|(_, value)| value)
    };
    let (Some(auth), Some(alert), Some(style)) = (find("auth"), find("alert"), find("style"))
    else {
        // An older shell resolves the bare label with no settings.
        return (
            "(presentation settings not reported; display not confirmable)".to_string(),
            false,
        );
    };
    let settings = format!("(auth={auth}, alert={alert}, style={style})");
    let banner_eligible =
        auth == "authorized" && alert == "enabled" && (style == "banner" || style == "alert");
    if banner_eligible {
        (
            format!("{settings} \u{2014} banner-eligible; display not confirmed (Focus is not visible to this check)"),
            false,
        )
    } else {
        (
            format!("{settings} \u{2014} macOS will not show a banner for these settings (Notification Center only, if at all)"),
            true,
        )
    }
}

/// Whether `XDG_CURRENT_DESKTOP` names Steam Deck game mode (`gamescope`), as the TS `isSteamDeckGameMode` read it.
fn steam_deck_game_mode_of(desktop: Option<&str>) -> bool {
    desktop == Some("gamescope")
}

/// The body of `notify` over what touches the machine: `game_mode` skips with one line and no host call; otherwise `show` is the
/// host's delivery, and its outcome is logged by backend label (`user-notifications;auth=..;alert=..;style=..`, `plugin`, other)
/// or, for a failure, by its error with a System Settings hint for a permission denial (logged once per boot, `denied_reported`).
/// Every line is fixed text plus the label, settings and error: the renderer's title and body are never logged.
fn notify_over<S, L>(game_mode: bool, show: S, mut log: L, denied_reported: &AtomicBool)
where
    S: FnOnce() -> Result<Value, String>,
    L: FnMut(Level, &str),
{
    if game_mode {
        log(Level::Info, "notify(): skipped (Steam Deck game mode)");
        return;
    }
    match show() {
        Ok(answer) => {
            let backend = answer.as_str().unwrap_or("");
            let mut parts = backend.split(';');
            let label = parts.next().unwrap_or("");
            if label == "user-notifications" {
                let fields: Vec<&str> = parts.collect();
                let (detail, quiet) = describe_user_notifications_settings(&fields);
                let line = format!("notify(): accepted by UserNotifications {detail}");
                log(if quiet { Level::Warning } else { Level::Info }, &line);
            } else if label == "plugin" {
                log(
                    Level::Info,
                    "notify(): handed to tauri-plugin-notification (delivery not confirmable)",
                );
            } else {
                log(
                    Level::Info,
                    "notify(): handed off (delivery not confirmable)",
                );
            }
        }
        Err(error) => {
            let denied = error.starts_with(NOTIFICATION_AUTH_DENIED_PREFIX);
            if denied && denied_reported.swap(true, Ordering::SeqCst) {
                return;
            }
            let hint = if denied {
                " \u{2014} enable GameLib in System Settings \u{2192} Notifications"
            } else {
                ""
            };
            log(
                Level::Warning,
                &format!("notify(): not delivered ({error}){hint}"),
            );
        }
    }
}

/// `notify` (send job, slice `app-shell`): shows the notification through the host's `AppOp::Notify` on its own short-lived thread (the
/// macOS delivery waits up to two completion timeouts, which must not stall the slice's other sends), holding a shutdown registrant
/// while it runs. It never fails: a delivery failure is a log line, as in the sidecar.
pub(crate) fn run_notify(
    host: &Arc<dyn NativeHost>,
    title: String,
    body: String,
) -> Result<(), String> {
    let host = Arc::clone(host);
    let registrant = gamelib_core::shutdown::global().register("native-notify");
    thread::Builder::new()
        .name("native-notify".to_string())
        .spawn(move || {
            let _held = registrant;
            notify_over(
                steam_deck_game_mode_of(std::env::var("XDG_CURRENT_DESKTOP").ok().as_deref()),
                || {
                    host.app_call(
                        AppOp::Notify,
                        vec![Value::String(title), Value::String(body)],
                    )
                },
                log_backend,
                &NOTIFY_AUTH_DENIED_REPORTED,
            );
        })
        .map(|_| ())
        .map_err(|_| "could not start the notification thread".to_string())
}

/// The wake-lock ids the renderer's `lock` holds.
#[derive(Debug, PartialEq, Eq)]
struct HeldWakeLocks {
    /// The held `prevent-app-suspension` id (a download), if any.
    power: Option<u32>,
    /// The held `prevent-display-sleep` id (a running game), if any.
    display: Option<u32>,
}

/// Positional args of `lock`: exactly one boolean (`playing`).
type LockArgs = (bool,);

/// Validate the args of a `lock` send: one boolean.
pub(crate) fn parse_lock(args: &[Value]) -> Result<SendPayload, &'static str> {
    let (playing,) =
        serde_json::from_value::<LockArgs>(Value::Array(args.to_vec())).map_err(|_| "bad-args")?;
    Ok(SendPayload::Lock(playing))
}

/// Validate the args of an `unlock` send: none.
pub(crate) fn parse_unlock(args: &[Value]) -> Result<SendPayload, &'static str> {
    if args.is_empty() {
        Ok(SendPayload::Unlock)
    } else {
        Err("too_big")
    }
}

/// `lock(playing)` over the held ids and a starter: `false` holds one `prevent-app-suspension` lock and `true` one
/// `prevent-display-sleep` lock, each only when none of its kind is held, so repeated calls never hold a second lock of a kind (T-98-12).
fn lock_over<S>(held: &Mutex<HeldWakeLocks>, playing: bool, mut start: S) -> Result<(), String>
where
    S: FnMut(&'static str) -> Result<u32, String>,
{
    let mut held = held.lock().unwrap_or_else(|e| e.into_inner());
    if playing {
        if held.display.is_none() {
            held.display = Some(start(WAKE_LOCK_KIND_DISPLAY)?);
        }
    } else if held.power.is_none() {
        held.power = Some(start(WAKE_LOCK_KIND_SYSTEM)?);
    }
    Ok(())
}

/// `unlock` over the held ids and a stopper: releases both kinds and forgets the ids (a second `unlock` stops nothing). A stop that
/// fails still forgets its id, as the sidecar did.
fn unlock_over<P>(held: &Mutex<HeldWakeLocks>, mut stop: P) -> Result<(), String>
where
    P: FnMut(u32) -> Result<(), String>,
{
    let mut held = held.lock().unwrap_or_else(|e| e.into_inner());
    let ids = [held.power.take(), held.display.take()];
    let mut failed = false;
    for id in ids.into_iter().flatten() {
        if stop(id).is_err() {
            failed = true;
        }
    }
    if failed {
        Err("unlock: a wake lock could not be released".to_string())
    } else {
        Ok(())
    }
}

/// `lock` (send job, slice `app-shell`): the OS power assertion, over `wake_lock_start_shared`. The exit path's `wake_lock_release_all` still
/// releases whatever is held.
pub(crate) fn run_lock(playing: bool) -> Result<(), String> {
    lock_over(&HELD_WAKE_LOCKS, playing, wake_lock_start_shared)
}

/// `unlock` (send job, slice `app-shell`): releases both locks, over `wake_lock_stop`.
pub(crate) fn run_unlock() -> Result<(), String> {
    unlock_over(&HELD_WAKE_LOCKS, wake_lock_stop)
}

/// The longest id an `abort` send takes, in UTF-16 units (the TS schema's bound): an app name or a Wine version.
const ABORT_ID_MAX_UTF16: usize = 256;

/// Validate the args of an `abort` send: exactly one non-empty string of at most [`ABORT_ID_MAX_UTF16`] units.
pub(crate) fn parse_abort(args: &[Value]) -> Result<SendPayload, &'static str> {
    match args {
        [Value::String(id)] if id.is_empty() => Err("too_small"),
        [Value::String(id)] if id.encode_utf16().count() > ABORT_ID_MAX_UTF16 => Err("too_big"),
        [Value::String(id)] => Ok(SendPayload::Abort(id.clone())),
        _ => Err("bad-args"),
    }
}

/// `abort` (send job, slice `app-shell`): cancels the Rust work that answers to `id`. A Wine-manager install of that
/// version is cancelled first (Phase 87, 87-20, D-14); any other id goes to the runner abort table, which holds the
/// Epic, GOG and Amazon runs and the EOS overlay install (under the overlay's app name). An id nothing answers to is one
/// logged line (T-98.2-11).
pub(crate) fn run_abort(id: &str) -> Result<(), String> {
    abort_over(
        id,
        |id| crate::wine_dispatch::cancel_install_for_abort(&[json!(id)]),
        |id| crate::launch_dispatch::rpc_launch_runner_abort(&[json!(id)]),
        |level, line| gamelib_log::log(Prefix::Backend, level, line),
    );
    Ok(())
}

/// Asks the two owners of [`run_abort`] to end what answers to `id`, and logs nothing: `Ok(false)` when neither held it.
/// Stop (`game_control_native`) asks this way, because a running game that no run answers to is its normal case.
pub(crate) fn abort_owners(id: &str) -> Result<bool, String> {
    ask_owners(
        id,
        |id| crate::wine_dispatch::cancel_install_for_abort(&[json!(id)]),
        |id| crate::launch_dispatch::rpc_launch_runner_abort(&[json!(id)]),
    )
}

/// The two owners in their order: a Wine-manager install, then the runner abort table.
fn ask_owners(
    id: &str,
    cancel_wine_install: impl FnOnce(&str) -> bool,
    abort_run: impl FnOnce(&str) -> Result<Value, String>,
) -> Result<bool, String> {
    if cancel_wine_install(id) {
        return Ok(true);
    }
    Ok(abort_run(id)? == Value::Bool(true))
}

/// The body of [`run_abort`] over its two owners and the log.
fn abort_over(
    id: &str,
    cancel_wine_install: impl FnOnce(&str) -> bool,
    abort_run: impl FnOnce(&str) -> Result<Value, String>,
    log: impl FnOnce(Level, &str),
) {
    match ask_owners(id, cancel_wine_install, abort_run) {
        Ok(true) => {}
        Ok(false) => log(
            Level::Error,
            &format!("Aborting not possible. Could not find a matching abort controller for {id}"),
        ),
        Err(word) => log(Level::Warning, &format!("Aborting {id} failed: {word}")),
    }
}

/// Validate the args of a `relaunchApp` send: none.
pub(crate) fn parse_relaunch_app(args: &[Value]) -> Result<SendPayload, &'static str> {
    if args.is_empty() {
        Ok(SendPayload::Relaunch)
    } else {
        Err("too_big")
    }
}

/// Validate the args of a `quit` send: none.
pub(crate) fn parse_quit(args: &[Value]) -> Result<SendPayload, &'static str> {
    if args.is_empty() {
        Ok(SendPayload::Quit)
    } else {
        Err("too_big")
    }
}

/// `relaunchApp` (send job, slice `app-shell`): sets the relaunch latch (so an app exit asked for meanwhile is dropped, T-98-13) and
/// restarts the app through the host's `AppOp::Relaunch` on its own thread. The restart never returns when it works: called off the
/// main thread, Tauri's `restart()` asks the event loop to exit and then sleeps this thread for good, so it must not be the slice
/// worker (which holds a shutdown registrant that exit would wait on). A relaunch that fails clears the latch, or the app would be
/// unquittable.
pub(crate) fn run_relaunch_app(
    host: &Arc<dyn NativeHost>,
    latch: &'static RelaunchLatch,
) -> Result<(), String> {
    latch.begin();
    let host = Arc::clone(host);
    let spawned = thread::Builder::new()
        .name("native-relaunch".to_string())
        .spawn(move || {
            if host.app_call(AppOp::Relaunch, Vec::new()).is_err() {
                latch.clear();
                log_backend(Level::Warning, "relaunchApp: the relaunch failed");
            }
        });
    match spawned {
        Ok(_) => Ok(()),
        Err(_) => {
            latch.clear();
            Err("could not start the relaunch thread".to_string())
        }
    }
}

/// `openAppManagementSettings` (send job): on macOS hands exactly [`APP_MANAGEMENT_SETTINGS_URL`] to the host's opener (on its own
/// short-lived thread, as `openExternalUrl` does); elsewhere nothing is opened and one fixed line says so.
pub(crate) fn run_open_app_management_settings(host: &Arc<dyn NativeHost>) -> Result<(), String> {
    open_app_management_settings_for(host, cfg!(target_os = "macos"))
}

fn open_app_management_settings_for(
    host: &Arc<dyn NativeHost>,
    is_macos: bool,
) -> Result<(), String> {
    if !is_macos {
        log_backend(
            Level::Info,
            "openAppManagementSettings ignored: App Management exists only on macOS",
        );
        return Ok(());
    }
    open_external_url(host, APP_MANAGEMENT_SETTINGS_URL.to_string())
}

/// What the logical CPU count is, as `os.cpus().length` was: the parallelism the OS reports, or 1 when it cannot say.
fn max_cpus_of(parallelism: io::Result<std::num::NonZeroUsize>) -> usize {
    parallelism.map(|n| n.get()).unwrap_or(1)
}

/// The synchronous body of `getMaxCpus`: nothing in it waits.
fn get_max_cpus_now(args: &[Value]) -> Result<Value, String> {
    parse_no_args("getMaxCpus", args)?;
    Ok(json!(max_cpus_of(std::thread::available_parallelism())))
}

/// `getMaxCpus` (invoke, slice `app-shell`): a positive integer, the CPU count the Settings screen offers as the ceiling.
pub(crate) fn get_max_cpus(_ctx: Arc<NativeCtx>, args: Vec<Value>) -> NativeFuture {
    Box::pin(async move {
        let answer = get_max_cpus_now(&args);
        if answer.is_ok() {
            note_first_answer(&GET_MAX_CPUS_NOTED, GET_MAX_CPUS_NOTE);
        }
        answer
    })
}

/// Validate the args of a `frontendReady` send: none.
pub(crate) fn parse_frontend_ready(args: &[Value]) -> Result<SendPayload, &'static str> {
    if args.is_empty() {
        Ok(SendPayload::FrontendReady)
    } else {
        Err("too_big")
    }
}

/// The bundled `public` directory the changelog is read from, set once at boot (`info_dispatch::bundled_public_dir`).
static PUBLIC_DIR: std::sync::OnceLock<PathBuf> = std::sync::OnceLock::new();

/// Records the bundled `public` directory (`None` when the app root could not be resolved: the changelog then answers null). A
/// second call changes nothing.
pub(crate) fn install_public_dir(public_dir: Option<PathBuf>) {
    if let Some(dir) = public_dir {
        let _ = PUBLIC_DIR.set(dir);
    }
}

/// The login background's files: the disk, read whole.
struct DiskLoginFiles;

impl gamelib_app::app_shell::LoginBackgroundFiles for DiskLoginFiles {
    fn exists(&self, path: &str) -> bool {
        Path::new(path).exists()
    }

    fn read(&self, path: &str) -> Result<Vec<u8>, String> {
        std::fs::read(path).map_err(|error| error.kind().to_string())
    }
}

/// The stored `loginBackgroundPath`, the one input of the login background: read from the settings, never from the renderer (the
/// channel takes no argument, T-98.4-24).
fn stored_login_background_path() -> Option<String> {
    let engine = engine_dispatch::engine_ctx()?;
    gamelib_engine::config::global_settings_merged(engine, &crate::settings_native::boot_facts())
        .get("loginBackgroundPath")
        .and_then(Value::as_str)
        .map(str::to_string)
}

/// `getLoginBackground` over a setting and its files: a `data:` URL, or `""` for "use the bundled artwork". Never rejects once the
/// args are valid.
fn login_background_over(
    args: &[Value],
    setting: Option<&str>,
    files: &dyn gamelib_app::app_shell::LoginBackgroundFiles,
) -> Result<Value, String> {
    parse_no_args("getLoginBackground", args)?;
    Ok(Value::String(gamelib_app::app_shell::login_background(
        setting, files,
    )))
}

/// `getLoginBackground` (invoke, slice `app-shell`): the Manage Accounts background as a `data:` URL, read on a plain thread (an
/// image can be megabytes). Only the six image extensions are read and an unreadable path answers `""`.
pub(crate) fn get_login_background(_ctx: Arc<NativeCtx>, args: Vec<Value>) -> NativeFuture {
    Box::pin(async move {
        parse_no_args("getLoginBackground", &args)?;
        let answer = on_plain_thread("native-login-background", move || {
            login_background_over(
                &[],
                stored_login_background_path().as_deref(),
                &DiskLoginFiles,
            )
        })
        .await
        .unwrap_or_else(|_| Ok(Value::String(String::new())))?;
        note_first_answer(&GET_LOGIN_BACKGROUND_NOTED, GET_LOGIN_BACKGROUND_NOTE);
        Ok(answer)
    })
}

/// The class a failed changelog read is logged as: the error code Node named.
fn changelog_failure_code(kind: io::ErrorKind) -> &'static str {
    match kind {
        io::ErrorKind::NotFound => "ENOENT",
        io::ErrorKind::PermissionDenied => "EACCES",
        io::ErrorKind::IsADirectory => "EISDIR",
        _ => "EIO",
    }
}

/// `getCurrentChangelog` over a directory: the parsed entry, or null with one error line (the failure class, never the path).
fn changelog_over(
    args: &[Value],
    public_dir: Option<&Path>,
    log: &dyn Fn(Level, &str),
) -> Result<Value, String> {
    parse_no_args("getCurrentChangelog", args)?;
    let read = match public_dir {
        Some(dir) => std::fs::read_to_string(dir.join("changelog.json")).map_err(|error| {
            gamelib_app::app_shell::ChangelogReadFailure {
                code: changelog_failure_code(error.kind()).to_string(),
            }
        }),
        None => Err(gamelib_app::app_shell::ChangelogReadFailure {
            code: "ENOENT".to_string(),
        }),
    };
    let reply = gamelib_app::app_shell::changelog(read);
    if let Some(line) = &reply.log {
        log(Level::Error, line);
    }
    Ok(reply.entry)
}

/// `getCurrentChangelog` (invoke, slice `app-shell`): the bundled `changelog.json`, or null.
pub(crate) fn get_current_changelog(_ctx: Arc<NativeCtx>, args: Vec<Value>) -> NativeFuture {
    Box::pin(async move {
        parse_no_args("getCurrentChangelog", &args)?;
        let answer = on_plain_thread("native-changelog", || {
            changelog_over(
                &[],
                PUBLIC_DIR.get().map(PathBuf::as_path),
                &|level, line| log_backend(level, line),
            )
        })
        .await
        .unwrap_or(Ok(Value::Null))?;
        note_first_answer(&GET_CURRENT_CHANGELOG_NOTED, GET_CURRENT_CHANGELOG_NOTE);
        Ok(answer)
    })
}

/// `getLatestReleases` (invoke, slice `app-shell`): an empty list, as it was (the update notice stays off, D-08).
pub(crate) fn get_latest_releases(_ctx: Arc<NativeCtx>, args: Vec<Value>) -> NativeFuture {
    Box::pin(async move {
        parse_no_args("getLatestReleases", &args)?;
        note_first_answer(&GET_LATEST_RELEASES_NOTED, GET_LATEST_RELEASES_NOTE);
        Ok(Value::Array(gamelib_app::app_shell::latest_releases()))
    })
}

/// What `getAppManagementStatus` answers (`AppManagementStatus` in `common/types.ts`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum AppManagementStatus {
    Granted,
    Denied,
    Unknown,
    NotNeeded,
}

impl AppManagementStatus {
    fn word(self) -> &'static str {
        match self {
            AppManagementStatus::Granted => "granted",
            AppManagementStatus::Denied => "denied",
            AppManagementStatus::Unknown => "unknown",
            AppManagementStatus::NotNeeded => "not-needed",
        }
    }
}

/// `denied` for `EPERM` (the App Management gate), `unknown` for any other write error.
fn classify_probe_error(error: &io::Error) -> AppManagementStatus {
    if error.raw_os_error() == Some(EPERM) {
        AppManagementStatus::Denied
    } else {
        AppManagementStatus::Unknown
    }
}

/// The word a log line carries for an error: the POSIX code name, never the message (which can hold the path).
fn error_code_word(error: &io::Error) -> &'static str {
    match error.raw_os_error() {
        Some(1) => "EPERM",
        Some(2) => "ENOENT",
        Some(13) => "EACCES",
        Some(30) => "EROFS",
        Some(_) => "other",
        None => "none",
    }
}

/// The directory the probe file lives in: the CrossOver `bin` directory's grandparent's parent (`bin` -> `CrossOver` ->
/// `SharedSupport` -> `Contents`), which stops at the root as `path.resolve` does.
fn probe_directory(bin_dir: &str) -> PathBuf {
    let mut dir = PathBuf::from(bin_dir);
    for _ in 0..3 {
        if !dir.pop() {
            break;
        }
    }
    dir
}

/// The App Management probe (quick 261026-b9r), generic over what touches the machine so a test needs no CrossOver. Off macOS, or
/// with no CrossOver, the answer is `not-needed` and nothing is written. Otherwise it writes the probe file inside the bundle's
/// `Contents`: `EPERM` is `denied`, any other error `unknown`, and a write that succeeds is `granted` (a probe file that cannot be
/// removed afterwards is warned about and still `granted`). Log lines carry the error code word only, never a path.
///
/// An `EPERM` probe deliberately makes macOS list GameLib (toggled off) under System Settings > Privacy & Security > App
/// Management, so the user only has to flip the switch.
fn app_management_status_over<R, W, U, L>(
    is_macos: bool,
    resolve_bin_dir: R,
    write: W,
    unlink: U,
    mut log: L,
) -> AppManagementStatus
where
    R: FnOnce() -> Option<String>,
    W: FnOnce(&Path) -> io::Result<()>,
    U: FnOnce(&Path) -> io::Result<()>,
    L: FnMut(Level, &str),
{
    if !is_macos {
        return AppManagementStatus::NotNeeded;
    }
    let Some(bin_dir) = resolve_bin_dir() else {
        return AppManagementStatus::NotNeeded;
    };
    let probe = probe_directory(&bin_dir).join(APP_MANAGEMENT_PROBE_NAME);
    if let Err(error) = write(&probe) {
        let status = classify_probe_error(&error);
        log(
            Level::Info,
            &format!(
                "App Management probe failed (code {}) -> {}",
                error_code_word(&error),
                status.word()
            ),
        );
        return status;
    }
    if let Err(error) = unlink(&probe) {
        log(
            Level::Warning,
            &format!(
                "App Management probe file could not be removed (code {}); access itself is granted",
                error_code_word(&error)
            ),
        );
    }
    AppManagementStatus::Granted
}

/// Where CrossOver's `bin` directory is, from the engine crate's lookup the sidecar reached over `rustInvoke` (no hints: the
/// persisted wine installation is a value the shell cannot read itself, and the probe never passed one). A failed lookup is "no
/// CrossOver". The op drives its own runtime, so it must run on a plain thread.
fn production_bin_dir() -> Option<String> {
    match engine_dispatch::rpc_cx_resolve_bin_dir(&[json!({ "hintWineBins": [] })]) {
        Ok(Value::String(dir)) if !dir.is_empty() => Some(dir),
        _ => None,
    }
}

/// The probe over the real machine.
fn production_app_management_status() -> AppManagementStatus {
    app_management_status_over(
        cfg!(target_os = "macos"),
        production_bin_dir,
        |path: &Path| std::fs::write(path, ""),
        |path: &Path| std::fs::remove_file(path),
        |level, line: &str| log_backend(level, line),
    )
}

/// `getAppManagementStatus` (invoke, slice `app-shell`): the probe, run only when asked (never at boot). A probe thread that cannot
/// answer is `unknown`, so the renderer never sees a rejection for it.
pub(crate) fn get_app_management_status(_ctx: Arc<NativeCtx>, args: Vec<Value>) -> NativeFuture {
    Box::pin(async move {
        parse_no_args("getAppManagementStatus", &args)?;
        let status = on_plain_thread("native-app-management", production_app_management_status)
            .await
            .unwrap_or(AppManagementStatus::Unknown);
        note_first_answer(
            &GET_APP_MANAGEMENT_STATUS_NOTED,
            GET_APP_MANAGEMENT_STATUS_NOTE,
        );
        Ok(Value::String(status.word().to_string()))
    })
}

/// The keys of the one options object `openDialog` takes, and the longest each text may be, in UTF-16 code units (the sidecar's zod
/// `z.strictObject` counted string length): the renderer's `OpenDialogOptions`, nothing more.
const OPEN_DIALOG_KEYS: [&str; 7] = [
    "title",
    "defaultPath",
    "buttonLabel",
    "filters",
    "properties",
    "message",
    "securityScopedBookmarks",
];
const OPEN_DIALOG_TITLE_MAX_UTF16: usize = 1024;
const OPEN_DIALOG_DEFAULT_PATH_MAX_UTF16: usize = 4096;
const OPEN_DIALOG_BUTTON_LABEL_MAX_UTF16: usize = 1024;
const OPEN_DIALOG_MESSAGE_MAX_UTF16: usize = 4096;
const OPEN_DIALOG_FILTERS_MAX: usize = 64;
const OPEN_DIALOG_FILTER_NAME_MAX_UTF16: usize = 1024;
const OPEN_DIALOG_EXTENSIONS_MAX: usize = 256;
const OPEN_DIALOG_EXTENSION_MAX_UTF16: usize = 256;
const OPEN_DIALOG_PROPERTIES_MAX: usize = 16;
/// The values `properties` may hold (Electron's `OpenDialogOptions.properties`).
const OPEN_DIALOG_PROPERTIES: [&str; 9] = [
    "openFile",
    "openDirectory",
    "multiSelections",
    "showHiddenFiles",
    "createDirectory",
    "promptToCreate",
    "noResolveAliases",
    "treatPackageAsDirectory",
    "dontAddToRecent",
];

/// One failed check of the `openDialog` options: the zod-style path of the argument and the code. Never the value (T-98-14).
type OpenDialogRefusal = (String, &'static str);

fn open_dialog_text(
    value: &Value,
    path: String,
    max_utf16: usize,
) -> Result<(), OpenDialogRefusal> {
    match value {
        Value::String(text) if text.encode_utf16().count() <= max_utf16 => Ok(()),
        Value::String(_) => Err((path, "too_big")),
        _ => Err((path, "invalid_type")),
    }
}

fn open_dialog_list<'a>(
    value: &'a Value,
    path: &str,
    max_items: usize,
) -> Result<&'a Vec<Value>, OpenDialogRefusal> {
    match value {
        Value::Array(items) if items.len() <= max_items => Ok(items),
        Value::Array(_) => Err((path.to_string(), "too_big")),
        _ => Err((path.to_string(), "invalid_type")),
    }
}

fn check_open_dialog_filters(filters: &Value) -> Result<(), OpenDialogRefusal> {
    for (index, filter) in open_dialog_list(filters, "0.filters", OPEN_DIALOG_FILTERS_MAX)?
        .iter()
        .enumerate()
    {
        let here = format!("0.filters.{index}");
        let Value::Object(filter) = filter else {
            return Err((here, "invalid_type"));
        };
        if filter
            .keys()
            .any(|key| key != "name" && key != "extensions")
        {
            return Err((here, "unrecognized_keys"));
        }
        let Some(name) = filter.get("name") else {
            return Err((format!("{here}.name"), "invalid_type"));
        };
        open_dialog_text(
            name,
            format!("{here}.name"),
            OPEN_DIALOG_FILTER_NAME_MAX_UTF16,
        )?;
        let Some(extensions) = filter.get("extensions") else {
            return Err((format!("{here}.extensions"), "invalid_type"));
        };
        let extensions_path = format!("{here}.extensions");
        for (at, extension) in
            open_dialog_list(extensions, &extensions_path, OPEN_DIALOG_EXTENSIONS_MAX)?
                .iter()
                .enumerate()
        {
            open_dialog_text(
                extension,
                format!("{extensions_path}.{at}"),
                OPEN_DIALOG_EXTENSION_MAX_UTF16,
            )?;
        }
    }
    Ok(())
}

fn check_open_dialog_properties(properties: &Value) -> Result<(), OpenDialogRefusal> {
    for (index, property) in
        open_dialog_list(properties, "0.properties", OPEN_DIALOG_PROPERTIES_MAX)?
            .iter()
            .enumerate()
    {
        let here = format!("0.properties.{index}");
        match property {
            Value::String(word) if OPEN_DIALOG_PROPERTIES.contains(&word.as_str()) => {}
            Value::String(_) => return Err((here, "invalid_value")),
            _ => return Err((here, "invalid_type")),
        }
    }
    Ok(())
}

/// Checks the options object of an `openDialog` call as the sidecar's strict zod schema did: only the seven known keys, each text at
/// most its cap, at most 64 filters (each exactly a name and a list of at most 256 extensions) and at most 16 known `properties`.
fn check_open_dialog_options(
    options: &serde_json::Map<String, Value>,
) -> Result<(), OpenDialogRefusal> {
    if options
        .keys()
        .any(|key| !OPEN_DIALOG_KEYS.contains(&key.as_str()))
    {
        return Err(("0".to_string(), "unrecognized_keys"));
    }
    for (key, max) in [
        ("title", OPEN_DIALOG_TITLE_MAX_UTF16),
        ("defaultPath", OPEN_DIALOG_DEFAULT_PATH_MAX_UTF16),
        ("buttonLabel", OPEN_DIALOG_BUTTON_LABEL_MAX_UTF16),
        ("message", OPEN_DIALOG_MESSAGE_MAX_UTF16),
    ] {
        if let Some(value) = options.get(key) {
            open_dialog_text(value, format!("0.{key}"), max)?;
        }
    }
    if let Some(filters) = options.get("filters") {
        check_open_dialog_filters(filters)?;
    }
    if let Some(properties) = options.get("properties") {
        check_open_dialog_properties(properties)?;
    }
    if let Some(bookmarks) = options.get("securityScopedBookmarks") {
        if !bookmarks.is_boolean() {
            return Err(("0.securityScopedBookmarks".to_string(), "invalid_type"));
        }
    }
    Ok(())
}

/// Validates the args of an `openDialog` call: exactly one options object (as the sidecar's one-element `z.tuple` required). The
/// answer is the object itself, ready for the host's picker. A refusal is the fixed invalid-args marker naming the argument's path and
/// the zod code, never the value (T-98-14).
fn parse_open_dialog(args: &[Value]) -> Result<Value, String> {
    let channel = "openDialog";
    let [options] = args else {
        return Err(if args.len() > 1 {
            invalid_args(channel, &["(args)"], &["too_big"])
        } else {
            invalid_args(channel, &["0"], &["invalid_type"])
        });
    };
    let Value::Object(map) = options else {
        return Err(invalid_args(channel, &["0"], &["invalid_type"]));
    };
    check_open_dialog_options(map)
        .map_err(|(path, code)| invalid_args(channel, &[path.as_str()], &[code]))?;
    Ok(options.clone())
}

/// What `openDialog` answers for the host's reply: the first chosen path, or `false` for a cancel, an empty answer, a failed picker and
/// any answer that is not a path. The renderer reads the value directly (`path || return`), so a failure never rejects (as
/// `openDialogCallback` over `showOpenDialog`, which turned every failure into a cancel).
fn open_dialog_answer_of(reply: Result<Result<Value, String>, String>) -> Value {
    let first_path = |text: &Value| match text {
        Value::String(path) if !path.is_empty() => Some(path.clone()),
        _ => None,
    };
    match reply {
        Ok(Ok(Value::Array(paths))) => paths.first().and_then(first_path).map(Value::String),
        Ok(Ok(answer)) => first_path(&answer).map(Value::String),
        _ => None,
    }
    .unwrap_or(Value::Bool(false))
}

/// The body of `openDialog` over a given host: validate, then show the host's picker on the blocking pool (a modal OS panel must not
/// block the router's runtime). The picker holds no shutdown registrant: it stays open for as long as the person deliberates, and an
/// exit must not wait on them.
async fn open_dialog_over(host: Arc<dyn NativeHost>, args: Vec<Value>) -> Result<Value, String> {
    let options = parse_open_dialog(&args)?;
    let reply = tauri::async_runtime::spawn_blocking(move || {
        host.app_call(AppOp::DialogOpen, vec![options])
    })
    .await
    .map_err(|e| e.to_string());
    if matches!(reply, Ok(Err(_)) | Err(_)) {
        log_backend(Level::Warning, "openDialog: the picker failed");
    }
    Ok(open_dialog_answer_of(reply))
}

/// `openDialog` (invoke, slice `app-shell`): the OS open dialog, answering the first chosen path or `false`. Not a long-running
/// sidecar channel any more: a native invoke has no transport bound, so a picker left open for minutes is not dropped.
pub(crate) fn open_dialog(ctx: Arc<NativeCtx>, args: Vec<Value>) -> NativeFuture {
    let host = Arc::clone(&ctx.host);
    Box::pin(async move {
        let answer = open_dialog_over(host, args).await;
        if answer.is_ok() {
            note_first_answer(&OPEN_DIALOG_NOTED, OPEN_DIALOG_NOTE);
        }
        answer
    })
}

/// The prefix of an ack id Rust's engine dialogs issue (`gamelib-engine` `launch::dialogs`).
const ENGINE_ACK_PREFIX: &str = "engine:";

/// The prefix of an ack id the Rust Steam bridge head's dialogs issue (`gamelib-steambridge` `head::prod::HEAD_ACK_PREFIX`).
const HEAD_ACK_PREFIX: &str = "head:";

/// The longest `dialogDisplayed` ack id, in UTF-16 code units (the sidecar's zod `nonEmptyString(256)`).
pub(crate) const DIALOG_ACK_ID_MAX_UTF16: usize = 256;

/// The one line logged for an ack id no in-process handler owns. Fixed text: the id is renderer-supplied and never logged (T-98-15).
const DIALOG_ACK_DROPPED_LINE: &str =
    "dialogDisplayed: an acknowledgement for no known dialog was dropped";

/// Validate the args of a `dialogDisplayed` send: one non-empty string of at most 256 UTF-16 units. The `Err` is a fixed category
/// literal and never the id.
pub(crate) fn parse_dialog_displayed(args: &[Value]) -> Result<SendPayload, &'static str> {
    let (ack_id,) =
        serde_json::from_value::<(String,)>(Value::Array(args.to_vec())).map_err(|_| "bad-args")?;
    if ack_id.is_empty() {
        return Err("too-short");
    }
    if ack_id.encode_utf16().count() > DIALOG_ACK_ID_MAX_UTF16 {
        return Err("too-long");
    }
    Ok(SendPayload::DialogDisplayed(ack_id))
}

/// `dialogDisplayed` over the two in-process handlers and a logger: an `engine:` id goes to `engine`, a `head:` id to `head`, each
/// as the one `{ ackId }` object the op decodes, and any other id is dropped with one fixed line (the TS table of ids it once
/// resolved had no tracker). A handler that refuses or fails is one fixed line naming the owner; the id is never logged, and an id
/// the owner does not know acknowledges nothing (each handler matches it against its own pending set).
fn dialog_displayed_over<E, H, L>(ack_id: &str, engine: E, head: H, mut log: L)
where
    E: FnOnce(&[Value]) -> Result<Value, String>,
    H: FnOnce(&[Value]) -> Result<Value, String>,
    L: FnMut(Level, &str),
{
    let request = [json!({ "ackId": ack_id })];
    if ack_id.starts_with(ENGINE_ACK_PREFIX) {
        if engine(&request).is_err() {
            log(
                Level::Warning,
                "dialogDisplayed: the engine dialog acknowledgement failed",
            );
        }
    } else if ack_id.starts_with(HEAD_ACK_PREFIX) {
        if head(&request).is_err() {
            log(
                Level::Warning,
                "dialogDisplayed: the Steam bridge dialog acknowledgement failed",
            );
        }
    } else {
        log(Level::Info, DIALOG_ACK_DROPPED_LINE);
    }
}

/// `dialogDisplayed` (send job, slice `app-shell`): the renderer's "it is on screen" ack, routed in process by prefix to the engine's
/// and the Steam bridge's handlers. It runs on the slice worker, a plain thread, like the ops' own callers.
pub(crate) fn run_dialog_displayed(ack_id: &str) -> Result<(), String> {
    dialog_displayed_over(
        ack_id,
        engine_dispatch::rpc_dialog_displayed,
        steambridge_dispatch::rpc_steambridge_dialog_displayed,
        log_backend,
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ipc_contract::IPC_INVALID_ARGS_MARKER;
    use serde_json::json;
    use std::sync::Mutex;

    /// A login background's disk, in memory: the files it holds and the paths whose read fails.
    struct MemoryFiles {
        files: Vec<(&'static str, Vec<u8>)>,
        unreadable: Vec<&'static str>,
    }

    impl gamelib_app::app_shell::LoginBackgroundFiles for MemoryFiles {
        fn exists(&self, path: &str) -> bool {
            self.files.iter().any(|(name, _)| *name == path)
        }
        fn read(&self, path: &str) -> Result<Vec<u8>, String> {
            if self.unreadable.contains(&path) {
                return Err("denied".to_string());
            }
            self.files
                .iter()
                .find(|(name, _)| *name == path)
                .map(|(_, bytes)| bytes.clone())
                .ok_or_else(|| "missing".to_string())
        }
    }

    #[test]
    fn get_login_background_answers_a_data_url_for_a_png_and_empty_for_the_rest() {
        let files = MemoryFiles {
            files: vec![
                ("/art/bg.PNG", vec![137, 80, 78, 71]),
                ("/art/notes.txt", vec![1]),
                ("/art/locked.png", vec![1]),
            ],
            unreadable: vec!["/art/locked.png"],
        };
        let answer = |setting: Option<&str>| login_background_over(&[], setting, &files).unwrap();
        assert_eq!(
            answer(Some("/art/bg.PNG")),
            json!("data:image/png;base64,iVBORw==")
        );
        // A missing file, an extension that is no image, an unreadable file, an empty or absent setting: all `""`.
        for setting in [
            Some("/art/missing.png"),
            Some("/art/notes.txt"),
            Some("/art/locked.png"),
            Some(""),
            None,
        ] {
            assert_eq!(answer(setting), json!(""), "{setting:?}");
        }
    }

    #[test]
    fn the_three_app_shell_invokes_take_no_argument() {
        let files = MemoryFiles {
            files: Vec::new(),
            unreadable: Vec::new(),
        };
        for args in [
            vec![json!("extra")],
            vec![Value::Null],
            vec![json!(1), json!(2)],
        ] {
            let err = login_background_over(&args, None, &files).unwrap_err();
            assert!(err.starts_with(IPC_INVALID_ARGS_MARKER), "{err}");
            let err = changelog_over(&args, None, &|_, _| {}).unwrap_err();
            assert!(err.starts_with(IPC_INVALID_ARGS_MARKER), "{err}");
        }
    }

    #[test]
    fn get_current_changelog_answers_the_entry_and_null_with_one_line_when_it_cannot() {
        let dir = std::env::temp_dir().join(format!("gamelib-changelog-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let lines = Mutex::new(Vec::<String>::new());
        let log = |_: Level, line: &str| lines.lock().unwrap().push(line.to_string());

        std::fs::write(dir.join("changelog.json"), r#"{"id":"1.2.3","body":"x"}"#).unwrap();
        assert_eq!(
            changelog_over(&[], Some(&dir), &log).unwrap(),
            json!({ "id": "1.2.3", "body": "x" })
        );
        assert!(lines.lock().unwrap().is_empty());

        std::fs::write(dir.join("changelog.json"), "{ not json").unwrap();
        assert_eq!(changelog_over(&[], Some(&dir), &log).unwrap(), Value::Null);
        std::fs::remove_file(dir.join("changelog.json")).unwrap();
        assert_eq!(changelog_over(&[], Some(&dir), &log).unwrap(), Value::Null);
        assert_eq!(changelog_over(&[], None, &log).unwrap(), Value::Null);
        let lines = lines.lock().unwrap();
        assert_eq!(lines.len(), 3, "{lines:?}");
        // The failure class only: never the path or the text.
        assert!(lines.iter().all(|line| !line.contains("gamelib-changelog")));
        assert!(lines[0].contains("SyntaxError"), "{}", lines[0]);
        assert!(lines[1].contains("ENOENT"), "{}", lines[1]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn get_latest_releases_answers_an_empty_list() {
        let answer = tauri::async_runtime::block_on(get_latest_releases(
            Arc::new(NativeCtx::for_tests(Arc::new(NoAppHost), None)),
            Vec::new(),
        ));
        assert_eq!(answer, Ok(json!([])));
        let refused = tauri::async_runtime::block_on(get_latest_releases(
            Arc::new(NativeCtx::for_tests(Arc::new(NoAppHost), None)),
            vec![json!("x")],
        ))
        .unwrap_err();
        assert!(refused.starts_with(IPC_INVALID_ARGS_MARKER), "{refused}");
    }

    struct NoAppHost;
    impl NativeHost for NoAppHost {
        fn open_url(&self, _url: String) {}
        fn reveal_path(&self, _path: String) {}
    }

    #[test]
    fn parse_abort_takes_exactly_one_bounded_non_empty_string() {
        assert_eq!(
            parse_abort(&[json!("GE-Proton9-20")]),
            Ok(SendPayload::Abort("GE-Proton9-20".to_string()))
        );
        assert!(parse_abort(&[json!("a".repeat(ABORT_ID_MAX_UTF16))]).is_ok());
        for args in [
            vec![],
            vec![json!("")],
            vec![json!("a".repeat(ABORT_ID_MAX_UTF16 + 1))],
            vec![json!(1)],
            vec![Value::Null],
            vec![json!("a"), json!("b")],
        ] {
            assert!(parse_abort(&args).is_err(), "{args:?}");
        }
    }

    /// What [`abort_over`] asked of the runner table and logged, over the two owners' answers.
    fn abort_with(
        wine_owns: bool,
        runner: Result<Value, String>,
    ) -> (Vec<String>, Vec<(Level, String)>) {
        let asked = Mutex::new(Vec::new());
        let lines = Mutex::new(Vec::new());
        abort_over(
            "the-id",
            |_| wine_owns,
            |id| {
                asked.lock().unwrap().push(id.to_string());
                runner
            },
            |level, line| lines.lock().unwrap().push((level, line.to_string())),
        );
        (asked.into_inner().unwrap(), lines.into_inner().unwrap())
    }

    #[test]
    fn abort_offers_the_id_to_the_wine_install_first_then_to_the_runner_table() {
        assert_eq!(abort_with(true, Ok(json!(false))), (vec![], vec![]));
        assert_eq!(
            abort_with(false, Ok(json!(true))),
            (vec!["the-id".to_string()], vec![])
        );
    }

    #[test]
    fn abort_of_an_id_nothing_answers_to_is_one_logged_line() {
        let (_, lines) = abort_with(false, Ok(json!(false)));
        assert_eq!(
            lines,
            vec![(
                Level::Error,
                "Aborting not possible. Could not find a matching abort controller for the-id"
                    .to_string()
            )]
        );
        let (_, lines) = abort_with(false, Err("launch_runner_abort:not-ready".to_string()));
        assert_eq!(
            lines,
            vec![(
                Level::Warning,
                "Aborting the-id failed: launch_runner_abort:not-ready".to_string()
            )]
        );
    }

    /// A host whose `app_call` records what it was asked and answers a fixed reply.
    struct FakeApp {
        reply: Result<Value, String>,
        calls: Mutex<Vec<(AppOp, Vec<Value>)>>,
    }

    impl FakeApp {
        fn answering(reply: Result<Value, String>) -> Arc<FakeApp> {
            Arc::new(FakeApp {
                reply,
                calls: Mutex::new(Vec::new()),
            })
        }

        fn calls(&self) -> Vec<(AppOp, Vec<Value>)> {
            self.calls.lock().unwrap().clone()
        }
    }

    impl NativeHost for FakeApp {
        fn open_url(&self, _url: String) {}
        fn reveal_path(&self, _path: String) {}
        fn app_call(&self, op: AppOp, args: Vec<Value>) -> Result<Value, String> {
            self.calls.lock().unwrap().push((op, args));
            self.reply.clone()
        }
    }

    fn read_with(host: &Arc<FakeApp>, args: Vec<Value>) -> Result<Value, String> {
        let host: Arc<dyn NativeHost> = host.clone();
        tauri::async_runtime::block_on(clipboard_read_over(host, args))
    }

    #[test]
    fn clipboard_read_text_answers_the_hosts_text() {
        let host = FakeApp::answering(Ok(json!("abc")));
        assert_eq!(read_with(&host, vec![]), Ok(json!("abc")));
        assert_eq!(host.calls(), vec![(AppOp::ClipboardRead, vec![])]);
    }

    #[test]
    fn clipboard_read_text_keeps_an_empty_clipboard_as_the_empty_text() {
        let host = FakeApp::answering(Ok(json!("")));
        assert_eq!(read_with(&host, vec![]), Ok(json!("")));
    }

    #[test]
    fn clipboard_read_text_answers_the_empty_text_when_the_host_fails() {
        let host = FakeApp::answering(Err("boom".to_string()));
        assert_eq!(read_with(&host, vec![]), Ok(json!("")));
    }

    #[test]
    fn clipboard_read_text_answers_the_empty_text_for_a_non_string_answer() {
        for reply in [Value::Null, json!(7), json!(["a"]), json!({ "a": 1 })] {
            let host = FakeApp::answering(Ok(reply.clone()));
            assert_eq!(read_with(&host, vec![]), Ok(json!("")), "{reply}");
        }
    }

    #[test]
    fn clipboard_read_text_answers_the_empty_text_when_the_host_is_not_ready() {
        // The default `app_call` of a host that cannot reach the app.
        struct NoApp;
        impl NativeHost for NoApp {
            fn open_url(&self, _url: String) {}
            fn reveal_path(&self, _path: String) {}
        }
        let host: Arc<dyn NativeHost> = Arc::new(NoApp);
        assert_eq!(
            tauri::async_runtime::block_on(clipboard_read_over(host, vec![])),
            Ok(json!(""))
        );
    }

    #[test]
    fn clipboard_read_text_refuses_any_argument_without_asking_the_host() {
        for args in [
            vec![json!("extra")],
            vec![Value::Null],
            vec![json!(1), json!(2)],
        ] {
            let host = FakeApp::answering(Ok(json!("secret")));
            let err = read_with(&host, args).unwrap_err();
            assert!(err.starts_with(IPC_INVALID_ARGS_MARKER), "{err}");
            assert!(host.calls().is_empty());
        }
    }

    // ---- clipboardWriteText ----

    #[test]
    fn clipboard_write_text_accepts_one_string_and_nothing_else() {
        for text in ["", "hi", "ünï ☃ 😀", "ABCDE-FGHIJ-KLMNO"] {
            assert_eq!(
                parse_clipboard_write_text(&[json!(text)]),
                Ok(SendPayload::ClipboardWrite(text.to_string())),
                "{text}"
            );
        }
        for args in [
            vec![],
            vec![Value::Null],
            vec![json!(1)],
            vec![json!(true)],
            vec![json!(["a"])],
            vec![json!("a"), json!("b")],
        ] {
            assert!(parse_clipboard_write_text(&args).is_err(), "{args:?}");
        }
    }

    #[test]
    fn clipboard_write_text_is_capped_at_a_million_utf16_units() {
        let at_cap = "a".repeat(CLIPBOARD_WRITE_TEXT_MAX_UTF16);
        assert!(parse_clipboard_write_text(&[json!(at_cap)]).is_ok());
        let over = "a".repeat(CLIPBOARD_WRITE_TEXT_MAX_UTF16 + 1);
        assert_eq!(parse_clipboard_write_text(&[json!(over)]), Err("too-long"));
        // A character outside the BMP counts twice, as the zod length did.
        let wide = "😀".repeat(CLIPBOARD_WRITE_TEXT_MAX_UTF16 / 2 + 1);
        assert_eq!(parse_clipboard_write_text(&[json!(wide)]), Err("too-long"));
    }

    #[test]
    fn a_valid_clipboard_write_reaches_the_host_as_clipboard_write() {
        let host = FakeApp::answering(Ok(Value::Null));
        let dyn_host: Arc<dyn NativeHost> = host.clone();
        assert_eq!(
            run_clipboard_write_text(&dyn_host, "pasted".to_string()),
            Ok(())
        );
        assert_eq!(
            host.calls(),
            vec![(AppOp::ClipboardWrite, vec![json!("pasted")])]
        );
    }

    #[test]
    fn a_failed_clipboard_write_is_one_fixed_error_that_never_holds_the_text() {
        let secret = "SENTINEL-clipboard-text-4c1d";
        let host = FakeApp::answering(Err(format!("plugin failed on {secret}")));
        let dyn_host: Arc<dyn NativeHost> = host;
        let err = run_clipboard_write_text(&dyn_host, secret.to_string()).unwrap_err();
        assert_eq!(err, "clipboardWriteText: the write failed");
        assert!(!err.contains(secret));
    }

    // ---- getMaxCpus ----

    #[test]
    fn get_max_cpus_answers_a_positive_integer() {
        let answer = get_max_cpus_now(&[]).unwrap();
        assert!(answer.as_u64().is_some_and(|n| n >= 1), "{answer}");
    }

    #[test]
    fn get_max_cpus_falls_back_to_one_when_the_os_cannot_say() {
        assert_eq!(max_cpus_of(Err(io::Error::other("no"))), 1);
        assert_eq!(max_cpus_of(Ok(std::num::NonZeroUsize::new(8).unwrap())), 8);
    }

    #[test]
    fn get_max_cpus_refuses_any_argument() {
        let err = get_max_cpus_now(&[json!(1)]).unwrap_err();
        assert!(err.starts_with(IPC_INVALID_ARGS_MARKER), "{err}");
    }

    // ---- getAppManagementStatus: one test per appManagement.test.ts case ----

    const BIN: &str = "/Applications/CrossOver.app/Contents/SharedSupport/CrossOver/bin";

    /// The probe file inside [`BIN`]'s bundle, joined with the host's separator as the probe joins it.
    fn probe_path() -> String {
        Path::new("/Applications/CrossOver.app/Contents")
            .join(".gamelib-appmgmt-probe")
            .to_string_lossy()
            .into_owned()
    }

    /// What the probe was asked to touch, and what it logged.
    #[derive(Default)]
    struct Touched {
        written: Mutex<Vec<String>>,
        unlinked: Mutex<Vec<String>>,
        logs: Mutex<Vec<(Level, String)>>,
    }

    fn probe(
        is_macos: bool,
        bin_dir: Option<&str>,
        write: io::Result<()>,
        unlink: io::Result<()>,
    ) -> (AppManagementStatus, Touched) {
        let touched = Touched::default();
        let status = app_management_status_over(
            is_macos,
            || bin_dir.map(str::to_string),
            |path| {
                touched
                    .written
                    .lock()
                    .unwrap()
                    .push(path.to_string_lossy().into_owned());
                write
            },
            |path| {
                touched
                    .unlinked
                    .lock()
                    .unwrap()
                    .push(path.to_string_lossy().into_owned());
                unlink
            },
            |level, line| touched.logs.lock().unwrap().push((level, line.to_string())),
        );
        (status, touched)
    }

    fn os_error(code: i32) -> io::Error {
        io::Error::from_raw_os_error(code)
    }

    #[test]
    fn app_management_status_is_not_needed_off_macos_with_no_write() {
        let (status, touched) = probe(false, Some(BIN), Ok(()), Ok(()));
        assert_eq!(status, AppManagementStatus::NotNeeded);
        assert!(touched.written.lock().unwrap().is_empty());
    }

    #[test]
    fn app_management_status_does_not_look_for_crossover_off_macos() {
        let looked = AtomicBool::new(false);
        let status = app_management_status_over(
            false,
            || {
                looked.store(true, Ordering::SeqCst);
                Some(BIN.to_string())
            },
            |_| Ok(()),
            |_| Ok(()),
            |_, _| {},
        );
        assert_eq!(status, AppManagementStatus::NotNeeded);
        assert!(!looked.load(Ordering::SeqCst));
    }

    #[test]
    fn app_management_status_is_not_needed_on_macos_without_crossover() {
        let (status, touched) = probe(true, None, Ok(()), Ok(()));
        assert_eq!(status, AppManagementStatus::NotNeeded);
        assert!(touched.written.lock().unwrap().is_empty());
    }

    #[test]
    fn app_management_status_is_granted_at_the_exact_probe_path() {
        let (status, touched) = probe(true, Some(BIN), Ok(()), Ok(()));
        assert_eq!(status, AppManagementStatus::Granted);
        assert_eq!(*touched.written.lock().unwrap(), vec![probe_path()]);
        assert_eq!(*touched.unlinked.lock().unwrap(), vec![probe_path()]);
    }

    #[test]
    fn app_management_status_is_denied_for_an_eperm_write_and_never_unlinks() {
        let (status, touched) = probe(true, Some(BIN), Err(os_error(1)), Ok(()));
        assert_eq!(status, AppManagementStatus::Denied);
        assert!(touched.unlinked.lock().unwrap().is_empty());
    }

    #[test]
    fn app_management_status_is_unknown_for_any_other_write_error_and_never_unlinks() {
        // EACCES is POSIX ownership (a root-owned bundle), not the App Management gate.
        for code in [13, 2, 30, 5] {
            let (status, touched) = probe(true, Some(BIN), Err(os_error(code)), Ok(()));
            assert_eq!(status, AppManagementStatus::Unknown, "code {code}");
            assert!(touched.unlinked.lock().unwrap().is_empty());
        }
        let no_code = io::Error::other("no code");
        let (status, _) = probe(true, Some(BIN), Err(no_code), Ok(()));
        assert_eq!(status, AppManagementStatus::Unknown);
    }

    #[test]
    fn app_management_status_is_still_granted_when_the_probe_cannot_be_removed() {
        let (status, touched) = probe(true, Some(BIN), Ok(()), Err(os_error(1)));
        assert_eq!(status, AppManagementStatus::Granted);
        let logs = touched.logs.lock().unwrap();
        assert!(
            logs.iter().any(|(level, _)| *level == Level::Warning),
            "{logs:?}"
        );
    }

    #[test]
    fn app_management_logs_carry_the_error_code_word_and_never_a_path() {
        let (_, denied) = probe(true, Some(BIN), Err(os_error(1)), Ok(()));
        let (_, failed_unlink) = probe(true, Some(BIN), Ok(()), Err(os_error(13)));
        let lines: Vec<String> = denied
            .logs
            .lock()
            .unwrap()
            .iter()
            .chain(failed_unlink.logs.lock().unwrap().iter())
            .map(|(_, line)| line.clone())
            .collect();
        assert_eq!(lines.len(), 2, "{lines:?}");
        assert!(lines[0].contains("code EPERM") && lines[0].contains("denied"));
        assert!(lines[1].contains("code EACCES"));
        for line in &lines {
            assert!(
                !line.contains("CrossOver") && !line.contains(".gamelib"),
                "{line}"
            );
        }
    }

    #[test]
    fn the_probe_directory_is_the_bundles_contents_and_stops_at_the_root() {
        assert_eq!(
            probe_directory(BIN),
            PathBuf::from("/Applications/CrossOver.app/Contents")
        );
        assert_eq!(probe_directory("/a"), PathBuf::from("/"));
    }

    // ---- openAppManagementSettings ----

    /// A host that reports every URL it is asked to open.
    struct OpenerHost(std::sync::mpsc::Sender<String>);

    impl NativeHost for OpenerHost {
        fn open_url(&self, url: String) {
            let _ = self.0.send(url);
        }
        fn reveal_path(&self, _path: String) {}
    }

    #[test]
    fn open_app_management_settings_hands_exactly_the_fixed_url_to_the_host_on_macos() {
        let (tx, rx) = std::sync::mpsc::channel();
        let host: Arc<dyn NativeHost> = Arc::new(OpenerHost(tx));
        assert_eq!(open_app_management_settings_for(&host, true), Ok(()));
        let url = rx.recv_timeout(std::time::Duration::from_secs(5)).unwrap();
        assert_eq!(
            url,
            "x-apple.systempreferences:com.apple.preference.security?Privacy_AppBundles"
        );
        assert_eq!(url, APP_MANAGEMENT_SETTINGS_URL);
    }

    #[test]
    fn open_app_management_settings_records_nothing_off_macos() {
        let (tx, rx) = std::sync::mpsc::channel();
        let host: Arc<dyn NativeHost> = Arc::new(OpenerHost(tx));
        assert_eq!(open_app_management_settings_for(&host, false), Ok(()));
        assert!(rx
            .recv_timeout(std::time::Duration::from_millis(150))
            .is_err());
    }

    #[test]
    fn open_app_management_settings_takes_no_argument() {
        assert_eq!(
            parse_open_app_management_settings(&[]),
            Ok(SendPayload::OpenAppManagementSettings)
        );
        for args in [
            vec![json!("x")],
            vec![Value::Null],
            vec![json!(1), json!(2)],
        ] {
            assert!(
                parse_open_app_management_settings(&args).is_err(),
                "{args:?}"
            );
        }
    }

    // ---- the fixed pages ----

    const FIXED_PAGES: [(FixedPage, &str, &str); 4] = [
        (
            FixedPage::EpicLogin,
            "openLoginPage",
            "https://legendary.gl/epiclogin",
        ),
        (FixedPage::Kofi, "openKofiPage", "https://ko-fi.com/gamelib"),
        (
            FixedPage::WinePrefixFaq,
            "openWinePrefixFAQ",
            "https://wiki.winehq.org/FAQ#Wineprefixes",
        ),
        (
            FixedPage::SidInfo,
            "openSidInfoPage",
            "https://github.com/Heroic-Games-Launcher/HeroicGamesLauncher/wiki/How-To:-Epic-Alternative-Login",
        ),
    ];

    #[test]
    fn each_fixed_page_is_the_exact_url_the_ts_constant_named() {
        assert_eq!(EPIC_LOGIN_URL, "https://legendary.gl/epiclogin");
        assert_eq!(KOFI_PAGE_URL, "https://ko-fi.com/gamelib");
        assert_eq!(
            WINEPREFIX_FAQ_URL,
            "https://wiki.winehq.org/FAQ#Wineprefixes"
        );
        for (page, channel, url) in FIXED_PAGES {
            assert_eq!(page.url(), url, "{channel}");
            assert_eq!(page.channel(), channel);
        }
    }

    #[test]
    fn each_fixed_page_hands_exactly_its_url_to_the_host() {
        for (page, channel, url) in FIXED_PAGES {
            let (tx, rx) = std::sync::mpsc::channel();
            let host: Arc<dyn NativeHost> = Arc::new(OpenerHost(tx));
            assert_eq!(run_open_fixed_page(&host, page), Ok(()), "{channel}");
            let opened = rx.recv_timeout(std::time::Duration::from_secs(5)).unwrap();
            assert_eq!(opened, url, "{channel}");
        }
    }

    #[test]
    fn each_fixed_page_channel_takes_no_argument() {
        type Validator = fn(&[Value]) -> Result<SendPayload, &'static str>;
        let validators: [(FixedPage, Validator); 4] = [
            (FixedPage::EpicLogin, parse_open_login_page),
            (FixedPage::Kofi, parse_open_kofi_page),
            (FixedPage::WinePrefixFaq, parse_open_wine_prefix_faq),
            (FixedPage::SidInfo, parse_open_sid_info_page),
        ];
        for (page, validate) in validators {
            assert_eq!(validate(&[]), Ok(SendPayload::OpenFixedPage(page)));
            for args in [
                vec![json!("https://evil.example")],
                vec![Value::Null],
                vec![json!(1), json!(2)],
            ] {
                assert!(validate(&args).is_err(), "{page:?} {args:?}");
            }
        }
    }

    // ---- notify ----

    /// What `notify_over` logged, as `(level, line)`.
    fn notified(
        game_mode: bool,
        answer: Result<Value, String>,
        denied_reported: &AtomicBool,
    ) -> (Vec<(Level, String)>, bool) {
        let mut logs = Vec::new();
        let mut asked = false;
        notify_over(
            game_mode,
            || {
                asked = true;
                answer
            },
            |level, line| logs.push((level, line.to_string())),
            denied_reported,
        );
        (logs, asked)
    }

    fn quiet_notified(answer: Result<Value, String>) -> (Vec<(Level, String)>, bool) {
        notified(false, answer, &AtomicBool::new(false))
    }

    #[test]
    fn notify_is_skipped_in_steam_deck_game_mode_without_asking_the_host() {
        let (logs, asked) = notified(true, Ok(json!("plugin")), &AtomicBool::new(false));
        assert!(!asked);
        assert_eq!(
            logs,
            vec![(
                Level::Info,
                "notify(): skipped (Steam Deck game mode)".to_string()
            )]
        );
    }

    #[test]
    fn the_game_mode_flag_is_the_gamescope_desktop() {
        assert!(steam_deck_game_mode_of(Some("gamescope")));
        assert!(!steam_deck_game_mode_of(Some("KDE")));
        assert!(!steam_deck_game_mode_of(Some("")));
        assert!(!steam_deck_game_mode_of(None));
    }

    #[test]
    fn notify_logs_a_banner_eligible_user_notifications_label_as_info() {
        let (logs, asked) = quiet_notified(Ok(json!(
            "user-notifications;auth=authorized;alert=enabled;style=banner"
        )));
        assert!(asked);
        assert_eq!(logs.len(), 1);
        assert_eq!(logs[0].0, Level::Info);
        assert!(logs[0]
            .1
            .starts_with("notify(): accepted by UserNotifications (auth=authorized, alert=enabled, style=banner)"));
        assert!(logs[0].1.contains("banner-eligible"), "{}", logs[0].1);
    }

    #[test]
    fn notify_logs_a_style_alert_label_as_banner_eligible() {
        let (logs, _) = quiet_notified(Ok(json!(
            "user-notifications;auth=authorized;alert=enabled;style=alert"
        )));
        assert_eq!(logs[0].0, Level::Info);
        assert!(logs[0].1.contains("banner-eligible"));
    }

    #[test]
    fn notify_warns_when_the_user_notifications_settings_show_no_banner() {
        for label in [
            "user-notifications;auth=authorized;alert=enabled;style=none",
            "user-notifications;auth=provisional;alert=enabled;style=banner",
            "user-notifications;auth=authorized;alert=disabled;style=banner",
        ] {
            let (logs, _) = quiet_notified(Ok(json!(label)));
            assert_eq!(logs.len(), 1, "{label}");
            assert_eq!(logs[0].0, Level::Warning, "{label}");
            assert!(
                logs[0].1.contains("macOS will not show a banner"),
                "{}",
                logs[0].1
            );
        }
    }

    #[test]
    fn notify_logs_a_user_notifications_label_with_no_settings_as_unconfirmable() {
        for label in ["user-notifications", "user-notifications;auth=authorized"] {
            let (logs, _) = quiet_notified(Ok(json!(label)));
            assert_eq!(logs[0].0, Level::Info, "{label}");
            assert!(
                logs[0]
                    .1
                    .contains("presentation settings not reported; display not confirmable"),
                "{}",
                logs[0].1
            );
        }
    }

    #[test]
    fn notify_logs_the_plugin_and_any_other_label_as_handed_off() {
        let (plugin, _) = quiet_notified(Ok(json!("plugin")));
        assert_eq!(
            plugin,
            vec![(
                Level::Info,
                "notify(): handed to tauri-plugin-notification (delivery not confirmable)"
                    .to_string()
            )]
        );
        for answer in [json!("something-else"), Value::Null, json!(7)] {
            let (other, _) = quiet_notified(Ok(answer));
            assert_eq!(
                other,
                vec![(
                    Level::Info,
                    "notify(): handed off (delivery not confirmable)".to_string()
                )]
            );
        }
    }

    #[test]
    fn notify_warns_for_a_denied_permission_once_per_boot_with_the_settings_hint() {
        let reported = AtomicBool::new(false);
        let denied = || Err("notification:authorization-denied".to_string());
        let (first, _) = notified(false, denied(), &reported);
        assert_eq!(first.len(), 1);
        assert_eq!(first[0].0, Level::Warning);
        assert!(first[0].1.contains("enable GameLib in System Settings"));
        let (second, asked) = notified(false, denied(), &reported);
        assert!(asked && second.is_empty(), "{second:?}");
    }

    #[test]
    fn notify_logs_every_other_failure_without_the_hint() {
        let reported = AtomicBool::new(false);
        for _ in 0..2 {
            let (logs, _) = notified(
                false,
                Err("notification:delivery-timeout".to_string()),
                &reported,
            );
            assert_eq!(logs.len(), 1);
            assert_eq!(logs[0].0, Level::Warning);
            assert!(logs[0].1.contains("notification:delivery-timeout"));
            assert!(!logs[0].1.contains("System Settings"));
        }
    }

    #[test]
    fn the_denied_prefix_is_the_one_the_authorization_gate_answers() {
        use crate::notification_backend::{authorization_gate, AuthStatus};
        let err = authorization_gate(AuthStatus::Denied, None).unwrap_err();
        assert!(err.starts_with(NOTIFICATION_AUTH_DENIED_PREFIX), "{err}");
        let unknown = authorization_gate(AuthStatus::Unknown(7), None).unwrap_err();
        assert!(
            unknown.starts_with(NOTIFICATION_AUTH_DENIED_PREFIX),
            "{unknown}"
        );
    }

    #[test]
    fn notify_takes_one_strict_title_and_body_object() {
        assert_eq!(
            parse_notify(&[json!({ "title": "t", "body": "b" })]),
            Ok(SendPayload::Notify {
                title: "t".to_string(),
                body: "b".to_string()
            })
        );
        assert!(parse_notify(&[json!({ "title": "", "body": "" })]).is_ok());
        for args in [
            vec![],
            vec![Value::Null],
            vec![json!("t")],
            vec![json!({})],
            vec![json!({ "title": "t" })],
            vec![json!({ "body": "b" })],
            vec![json!({ "title": "t", "body": "b", "extra": 1 })],
            vec![json!({ "title": 1, "body": "b" })],
            vec![json!({ "title": "t", "body": null })],
            vec![json!([{ "title": "t", "body": "b" }])],
            vec![json!({ "title": "t", "body": "b" }), json!("x")],
        ] {
            assert!(parse_notify(&args).is_err(), "{args:?}");
        }
    }

    #[test]
    fn notify_title_and_body_are_capped_in_utf16_units() {
        let at = |title: usize, body: usize| {
            parse_notify(&[json!({ "title": "a".repeat(title), "body": "a".repeat(body) })])
        };
        assert!(at(NOTIFY_TITLE_MAX_UTF16, NOTIFY_BODY_MAX_UTF16).is_ok());
        assert_eq!(at(NOTIFY_TITLE_MAX_UTF16 + 1, 0), Err("too-long"));
        assert_eq!(at(0, NOTIFY_BODY_MAX_UTF16 + 1), Err("too-long"));
        // A character outside the BMP counts twice, as the zod length did.
        let wide = "😀".repeat(NOTIFY_TITLE_MAX_UTF16 / 2 + 1);
        assert_eq!(
            parse_notify(&[json!({ "title": wide, "body": "" })]),
            Err("too-long")
        );
    }

    /// A host that reports every `app_call` it is asked for.
    struct CallHost(
        std::sync::mpsc::Sender<(AppOp, Vec<Value>)>,
        Result<Value, String>,
    );

    impl NativeHost for CallHost {
        fn open_url(&self, _url: String) {}
        fn reveal_path(&self, _path: String) {}
        fn app_call(&self, op: AppOp, args: Vec<Value>) -> Result<Value, String> {
            let _ = self.0.send((op, args));
            self.1.clone()
        }
    }

    #[test]
    fn a_valid_notify_reaches_the_host_as_notify_with_the_title_and_body() {
        if steam_deck_game_mode_of(std::env::var("XDG_CURRENT_DESKTOP").ok().as_deref()) {
            return; // a game-mode machine skips by design
        }
        let (tx, rx) = std::sync::mpsc::channel();
        let host: Arc<dyn NativeHost> = Arc::new(CallHost(tx, Ok(json!("plugin"))));
        assert_eq!(
            run_notify(&host, "A title".to_string(), "A body".to_string()),
            Ok(())
        );
        let (op, args) = rx.recv_timeout(std::time::Duration::from_secs(5)).unwrap();
        assert_eq!(op, AppOp::Notify);
        assert_eq!(args, vec![json!("A title"), json!("A body")]);
    }

    #[test]
    fn notify_log_lines_never_hold_the_renderers_title_or_body() {
        let sentinel = "SENTINEL-title-91b2";
        let mut every_line = Vec::new();
        for answer in [
            Ok(json!("plugin")),
            Ok(json!(
                "user-notifications;auth=authorized;alert=enabled;style=none"
            )),
            Err("notification:delivery-failed: boom".to_string()),
            Err("notification:authorization-denied".to_string()),
        ] {
            // The function takes neither text, so no line can carry them; the host closure sees only a label or an error.
            let (logs, _) = quiet_notified(answer);
            every_line.extend(logs.into_iter().map(|(_, line)| line));
        }
        every_line.push(
            notified(true, Ok(Value::Null), &AtomicBool::new(false)).0[0]
                .1
                .clone(),
        );
        assert!(every_line.iter().all(|line| !line.contains(sentinel)));
    }

    // ---- lock and unlock ----

    fn held() -> Mutex<HeldWakeLocks> {
        Mutex::new(HeldWakeLocks {
            power: None,
            display: None,
        })
    }

    /// A starter that hands out ids 1, 2, ... and records each kind it was asked for.
    fn starter<'a>(
        asked: &'a mut Vec<&'static str>,
    ) -> impl FnMut(&'static str) -> Result<u32, String> + 'a {
        move |kind| {
            asked.push(kind);
            Ok(asked.len() as u32)
        }
    }

    #[test]
    fn lock_false_holds_one_suspension_lock_however_often_it_is_called() {
        let held = held();
        let mut asked = Vec::new();
        for _ in 0..3 {
            assert_eq!(lock_over(&held, false, starter(&mut asked)), Ok(()));
        }
        assert_eq!(asked, vec!["prevent-app-suspension"]);
        assert_eq!(
            *held.lock().unwrap(),
            HeldWakeLocks {
                power: Some(1),
                display: None
            }
        );
    }

    #[test]
    fn lock_true_holds_one_display_lock_however_often_it_is_called() {
        let held = held();
        let mut asked = Vec::new();
        for _ in 0..3 {
            assert_eq!(lock_over(&held, true, starter(&mut asked)), Ok(()));
        }
        assert_eq!(asked, vec!["prevent-display-sleep"]);
        assert_eq!(
            *held.lock().unwrap(),
            HeldWakeLocks {
                power: None,
                display: Some(1)
            }
        );
    }

    #[test]
    fn the_two_kinds_are_held_independently() {
        let held = held();
        let mut asked = Vec::new();
        lock_over(&held, false, starter(&mut asked)).unwrap();
        lock_over(&held, true, starter(&mut asked)).unwrap();
        lock_over(&held, false, starter(&mut asked)).unwrap();
        assert_eq!(
            asked,
            vec!["prevent-app-suspension", "prevent-display-sleep"]
        );
        assert_eq!(WAKE_LOCK_KIND_SYSTEM, "prevent-app-suspension");
        assert_eq!(WAKE_LOCK_KIND_DISPLAY, "prevent-display-sleep");
    }

    #[test]
    fn a_kind_another_owner_holds_is_held_for_the_renderer_too_and_only_its_own_id_goes() {
        // The launch funnel already holds the display for this game: lock(true) takes a hold of its own and no second
        // assertion (98.5-UAT #10), so the funnel's end cannot take it away.
        use crate::wake_lock::{wake_lock_kind, WakeLockKind, WakeLockRegistry};
        let registry = std::cell::RefCell::new(WakeLockRegistry::default());
        let funnel = registry
            .borrow_mut()
            .hold_with(WakeLockKind::Display, |_| Ok(()))
            .unwrap();
        let held = held();
        lock_over(&held, true, |kind| {
            registry.borrow_mut().hold_with(wake_lock_kind(kind)?, |_| {
                panic!("a second assertion was started")
            })
        })
        .unwrap();
        let own = held.lock().unwrap().display.expect("the renderer's own id");
        assert_ne!(own, funnel);

        let mut released = Vec::new();
        unlock_over(&held, |id| {
            released.push(id);
            registry
                .borrow_mut()
                .release_with(id, |_, _| panic!("the funnel still holds the display"))
        })
        .unwrap();
        assert_eq!(released, [own]);
        assert!(registry.borrow().holds(WakeLockKind::Display));
    }

    #[test]
    fn a_failed_start_holds_nothing_and_a_retry_can_succeed() {
        let held = held();
        assert_eq!(
            lock_over(&held, false, |_| Err("wake_lock_start:no".to_string())),
            Err("wake_lock_start:no".to_string())
        );
        assert_eq!(
            *held.lock().unwrap(),
            HeldWakeLocks {
                power: None,
                display: None
            }
        );
        let mut asked = Vec::new();
        assert_eq!(lock_over(&held, false, starter(&mut asked)), Ok(()));
        assert_eq!(asked.len(), 1);
    }

    #[test]
    fn unlock_stops_both_locks_and_a_second_unlock_stops_nothing() {
        let held = held();
        let mut asked = Vec::new();
        lock_over(&held, false, starter(&mut asked)).unwrap();
        lock_over(&held, true, starter(&mut asked)).unwrap();
        let mut stopped = Vec::new();
        assert_eq!(
            unlock_over(&held, |id| {
                stopped.push(id);
                Ok(())
            }),
            Ok(())
        );
        assert_eq!(stopped, vec![1, 2]);
        let mut again = Vec::new();
        assert_eq!(
            unlock_over(&held, |id| {
                again.push(id);
                Ok(())
            }),
            Ok(())
        );
        assert!(again.is_empty());
        // And a lock after an unlock holds a fresh one.
        let mut fresh = Vec::new();
        lock_over(&held, false, starter(&mut fresh)).unwrap();
        assert_eq!(fresh.len(), 1);
    }

    #[test]
    fn unlock_with_nothing_held_stops_nothing() {
        let held = held();
        let mut stopped = Vec::new();
        assert_eq!(
            unlock_over(&held, |id| {
                stopped.push(id);
                Ok(())
            }),
            Ok(())
        );
        assert!(stopped.is_empty());
    }

    #[test]
    fn a_failed_stop_still_forgets_the_id_and_reports_one_fixed_error() {
        let held = held();
        let mut asked = Vec::new();
        lock_over(&held, false, starter(&mut asked)).unwrap();
        let err =
            unlock_over(&held, |_| Err("wake_lock_stop:unknown-id 7".to_string())).unwrap_err();
        assert_eq!(err, "unlock: a wake lock could not be released");
        assert_eq!(held.lock().unwrap().power, None);
    }

    /// The renderer's sleep-assertion sequences (REQ-35-20, `reconcileSleepAssertionCalls`), driven through the same held ids the
    /// sidecar tests drove: each start and stop is recorded as `+kind` / `-id`, in order.
    fn replay(calls: &[&str]) -> (Vec<String>, HeldWakeLocks) {
        let held = held();
        let log = std::cell::RefCell::new(Vec::new());
        let next = std::cell::Cell::new(100u32);
        for call in calls {
            match *call {
                "lock(false)" | "lock(true)" => {
                    lock_over(&held, *call == "lock(true)", |kind| {
                        next.set(next.get() + 1);
                        log.borrow_mut().push(format!("+{kind}#{}", next.get()));
                        Ok(next.get())
                    })
                    .unwrap();
                }
                "unlock" => {
                    unlock_over(&held, |id| {
                        log.borrow_mut().push(format!("-{id}"));
                        Ok(())
                    })
                    .unwrap();
                }
                other => panic!("{other}"),
            }
        }
        let held = held.into_inner().unwrap();
        (log.into_inner(), held)
    }

    #[test]
    fn a_download_ending_while_the_game_plays_releases_the_system_lock_and_keeps_the_display_lock()
    {
        // 12:06 download starts, the game launches then plays, the download ends: unlock, then lock(true) for what is still wanted.
        let (log, held) = replay(&[
            "lock(false)",
            "lock(false)",
            "lock(true)",
            "unlock",
            "lock(true)",
        ]);
        assert_eq!(
            log,
            vec![
                "+prevent-app-suspension#101",
                "+prevent-display-sleep#102",
                "-101",
                "-102",
                "+prevent-display-sleep#103",
            ]
        );
        assert_eq!(
            held,
            HeldWakeLocks {
                power: None,
                display: Some(103)
            }
        );
    }

    #[test]
    fn a_game_quitting_while_a_download_runs_takes_the_system_lock_again() {
        let (log, held) = replay(&[
            "lock(false)",
            "lock(false)",
            "lock(true)",
            "unlock",
            "lock(false)",
        ]);
        assert_eq!(
            log.last().map(String::as_str),
            Some("+prevent-app-suspension#103")
        );
        assert_eq!(
            held,
            HeldWakeLocks {
                power: Some(103),
                display: None
            }
        );
    }

    #[test]
    fn a_solo_game_launch_takes_only_the_display_lock() {
        let (log, _) = replay(&["lock(true)", "unlock"]);
        assert_eq!(log, vec!["+prevent-display-sleep#101", "-101"]);
    }

    #[test]
    fn lock_takes_one_boolean_and_unlock_none() {
        assert_eq!(parse_lock(&[json!(true)]), Ok(SendPayload::Lock(true)));
        assert_eq!(parse_lock(&[json!(false)]), Ok(SendPayload::Lock(false)));
        for args in [
            vec![],
            vec![Value::Null],
            vec![json!("true")],
            vec![json!(1)],
            vec![json!(0)],
            vec![json!(true), json!(false)],
        ] {
            assert!(parse_lock(&args).is_err(), "{args:?}");
        }
        assert_eq!(parse_unlock(&[]), Ok(SendPayload::Unlock));
        assert!(parse_unlock(&[json!(true)]).is_err());
    }

    // ---- relaunchApp ----

    fn wait_until(mut done: impl FnMut() -> bool) -> bool {
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
        while std::time::Instant::now() < deadline {
            if done() {
                return true;
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        done()
    }

    #[test]
    fn relaunch_app_sets_the_latch_and_asks_the_host_to_relaunch_off_the_caller_thread() {
        static LATCH: RelaunchLatch = RelaunchLatch::new();
        let (tx, rx) = std::sync::mpsc::channel();
        let host: Arc<dyn NativeHost> = Arc::new(CallHost(tx, Ok(Value::Null)));
        assert!(!LATCH.is_set());
        assert_eq!(run_relaunch_app(&host, &LATCH), Ok(()));
        let (op, args) = rx.recv_timeout(std::time::Duration::from_secs(5)).unwrap();
        assert_eq!((op, args), (AppOp::Relaunch, Vec::new()));
        // A relaunch that works is terminal for the process: the latch stays set.
        assert!(LATCH.is_set());
        assert!(crate::app_lifecycle::exit_suppressed(&LATCH));
    }

    #[test]
    fn a_failed_relaunch_clears_the_latch_so_the_app_can_still_quit() {
        static LATCH: RelaunchLatch = RelaunchLatch::new();
        let (tx, rx) = std::sync::mpsc::channel();
        let host: Arc<dyn NativeHost> = Arc::new(CallHost(tx, Err("boom".to_string())));
        assert_eq!(run_relaunch_app(&host, &LATCH), Ok(()));
        rx.recv_timeout(std::time::Duration::from_secs(5)).unwrap();
        assert!(wait_until(|| !LATCH.is_set()));
        assert!(!crate::app_lifecycle::exit_suppressed(&LATCH));
    }

    #[test]
    fn relaunch_app_takes_no_argument() {
        assert_eq!(parse_relaunch_app(&[]), Ok(SendPayload::Relaunch));
        for args in [
            vec![json!("x")],
            vec![Value::Null],
            vec![json!(1), json!(2)],
        ] {
            assert!(parse_relaunch_app(&args).is_err(), "{args:?}");
        }
    }

    // ---- openDialog ----

    fn dialog_with(host: &Arc<FakeApp>, args: Vec<Value>) -> Result<Value, String> {
        let host: Arc<dyn NativeHost> = host.clone();
        tauri::async_runtime::block_on(open_dialog_over(host, args))
    }

    #[test]
    fn open_dialog_answers_the_picked_path_and_hands_the_host_the_options_untouched() {
        let options = json!({
            "title": "Move install",
            "defaultPath": "/home/user/Games",
            "properties": ["openDirectory"],
            "filters": [{ "name": "Executables", "extensions": ["exe", "bat"] }],
        });
        let host = FakeApp::answering(Ok(json!("/home/user/Games/new")));
        assert_eq!(
            dialog_with(&host, vec![options.clone()]),
            Ok(json!("/home/user/Games/new"))
        );
        assert_eq!(host.calls(), vec![(AppOp::DialogOpen, vec![options])]);
    }

    #[test]
    fn open_dialog_answers_false_for_a_cancel() {
        let host = FakeApp::answering(Ok(Value::Null));
        assert_eq!(dialog_with(&host, vec![json!({})]), Ok(json!(false)));
    }

    #[test]
    fn open_dialog_answers_false_for_an_empty_answer() {
        for reply in [
            json!(""),
            json!([]),
            json!([""]),
            json!(7),
            json!({ "a": 1 }),
        ] {
            let host = FakeApp::answering(Ok(reply.clone()));
            assert_eq!(
                dialog_with(&host, vec![json!({})]),
                Ok(json!(false)),
                "{reply}"
            );
        }
    }

    #[test]
    fn open_dialog_answers_the_first_of_several_paths() {
        let host = FakeApp::answering(Ok(json!(["/a/one", "/a/two"])));
        assert_eq!(dialog_with(&host, vec![json!({})]), Ok(json!("/a/one")));
    }

    #[test]
    fn open_dialog_answers_false_when_the_picker_fails_and_never_rejects() {
        let host = FakeApp::answering(Err("dialog_open:bad-args".to_string()));
        assert_eq!(dialog_with(&host, vec![json!({})]), Ok(json!(false)));
        // The default `app_call` of a host that cannot reach the app.
        struct NoApp;
        impl NativeHost for NoApp {
            fn open_url(&self, _url: String) {}
            fn reveal_path(&self, _path: String) {}
        }
        let host: Arc<dyn NativeHost> = Arc::new(NoApp);
        assert_eq!(
            tauri::async_runtime::block_on(open_dialog_over(host, vec![json!({})])),
            Ok(json!(false))
        );
    }

    #[test]
    fn open_dialog_accepts_every_option_the_sidecar_schema_allowed() {
        for options in [
            json!({}),
            json!({
                "title": "t", "defaultPath": "/x", "buttonLabel": "Choose", "message": "m",
                "securityScopedBookmarks": true,
                "properties": ["openFile", "openDirectory", "multiSelections", "showHiddenFiles",
                    "createDirectory", "promptToCreate", "noResolveAliases",
                    "treatPackageAsDirectory", "dontAddToRecent"],
                "filters": [{ "name": "Executables", "extensions": ["exe", "bat"] }, { "name": "", "extensions": [] }],
            }),
        ] {
            assert_eq!(
                parse_open_dialog(std::slice::from_ref(&options)),
                Ok(options)
            );
        }
    }

    #[test]
    fn open_dialog_refuses_what_the_sidecar_schema_refused_and_never_asks_the_host() {
        let too_many_filters: Vec<Value> = (0..65)
            .map(|_| json!({ "name": "n", "extensions": [] }))
            .collect();
        let too_many_properties = vec![json!("openFile"); 17];
        let too_many_extensions = vec![json!("e"); 257];
        for args in [
            vec![],
            vec![Value::Null],
            vec![json!("x")],
            vec![json!([])],
            vec![json!({}), json!({})],
            vec![json!({ "title": "x", "smuggled": true })],
            vec![json!({ "title": 1 })],
            vec![json!({ "title": "t".repeat(1025) })],
            vec![json!({ "defaultPath": "p".repeat(4097) })],
            vec![json!({ "buttonLabel": "b".repeat(1025) })],
            vec![json!({ "message": "m".repeat(4097) })],
            vec![json!({ "securityScopedBookmarks": "yes" })],
            vec![json!({ "properties": ["openEverything"] })],
            vec![json!({ "properties": [1] })],
            vec![json!({ "properties": "openFile" })],
            vec![json!({ "properties": too_many_properties })],
            vec![json!({ "filters": [{ "name": "x", "extensions": ["a"], "extra": 1 }] })],
            vec![json!({ "filters": [{ "name": "x" }] })],
            vec![json!({ "filters": [{ "extensions": [] }] })],
            vec![json!({ "filters": [{ "name": 1, "extensions": [] }] })],
            vec![json!({ "filters": [{ "name": "x", "extensions": [1] }] })],
            vec![json!({ "filters": [{ "name": "x", "extensions": too_many_extensions }] })],
            vec![json!({ "filters": ["x"] })],
            vec![json!({ "filters": too_many_filters })],
        ] {
            let host = FakeApp::answering(Ok(json!("/secret/chosen")));
            let err = dialog_with(&host, args.clone()).unwrap_err();
            assert!(err.starts_with(IPC_INVALID_ARGS_MARKER), "{args:?}: {err}");
            assert!(err.contains("openDialog"), "{err}");
            assert!(host.calls().is_empty(), "{args:?}");
        }
    }

    #[test]
    fn open_dialog_counts_a_character_outside_the_bmp_twice_as_the_zod_length_did() {
        let at_cap = "a".repeat(OPEN_DIALOG_TITLE_MAX_UTF16);
        assert!(parse_open_dialog(&[json!({ "title": at_cap })]).is_ok());
        let wide = "\u{1F600}".repeat(OPEN_DIALOG_TITLE_MAX_UTF16 / 2 + 1);
        assert!(parse_open_dialog(&[json!({ "title": wide })]).is_err());
    }

    #[test]
    fn an_open_dialog_refusal_names_the_path_and_never_the_value() {
        let secret = "SENTINEL-dialog-path-9f2e";
        let err =
            parse_open_dialog(&[json!({ "defaultPath": 5, "title": secret, "extra": secret })])
                .unwrap_err();
        assert!(!err.contains(secret), "{err}");
        let err = parse_open_dialog(&[json!({ "properties": [secret] })]).unwrap_err();
        assert!(!err.contains(secret), "{err}");
        assert!(err.contains("invalid_value"), "{err}");
    }

    // ---- dialogDisplayed ----

    #[test]
    fn dialog_displayed_takes_one_non_empty_string_of_at_most_256_units() {
        assert_eq!(
            parse_dialog_displayed(&[json!("engine:abc")]),
            Ok(SendPayload::DialogDisplayed("engine:abc".to_string()))
        );
        assert!(parse_dialog_displayed(&[json!("a".repeat(256))]).is_ok());
        for args in [
            vec![],
            vec![json!("")],
            vec![json!("a".repeat(257))],
            vec![Value::Null],
            vec![json!(1)],
            vec![json!(["x"])],
            vec![json!("a"), json!("b")],
        ] {
            assert!(parse_dialog_displayed(&args).is_err(), "{args:?}");
        }
        // A character outside the BMP counts twice, as the zod length did.
        assert!(parse_dialog_displayed(&[json!("\u{1F600}".repeat(129))]).is_err());
    }

    /// What each owner and the log saw, in order.
    #[derive(Default)]
    struct AckSeen(Mutex<Vec<String>>);

    impl AckSeen {
        fn push(&self, line: String) {
            self.0.lock().unwrap().push(line);
        }
        fn lines(&self) -> Vec<String> {
            self.0.lock().unwrap().clone()
        }
    }

    fn route(
        ack_id: &str,
        engine: Result<Value, String>,
        head: Result<Value, String>,
    ) -> Vec<String> {
        let seen = AckSeen::default();
        dialog_displayed_over(
            ack_id,
            |args| {
                seen.push(format!("engine {}", Value::Array(args.to_vec())));
                engine
            },
            |args| {
                seen.push(format!("head {}", Value::Array(args.to_vec())));
                head
            },
            |level, line| seen.push(format!("log {level:?} {line}")),
        );
        seen.lines()
    }

    #[test]
    fn an_engine_ack_reaches_the_engine_handler_with_the_whole_id_and_nothing_else() {
        assert_eq!(
            route(
                "engine:x",
                Ok(json!(true)),
                Ok(json!({ "confirmed": true }))
            ),
            vec![r#"engine [{"ackId":"engine:x"}]"#.to_string()]
        );
    }

    #[test]
    fn a_head_ack_reaches_the_steam_bridge_handler_and_not_the_engine() {
        assert_eq!(
            route("head:y", Ok(json!(true)), Ok(json!({ "confirmed": false }))),
            vec![r#"head [{"ackId":"head:y"}]"#.to_string()]
        );
    }

    #[test]
    fn any_other_ack_reaches_neither_owner_and_logs_one_fixed_line_without_the_id() {
        let secret = "SENTINEL-ack-7d1b";
        let lines = route(secret, Ok(json!(true)), Ok(json!(true)));
        assert_eq!(lines.len(), 1, "{lines:?}");
        assert!(
            lines[0].starts_with("log Info dialogDisplayed:"),
            "{lines:?}"
        );
        assert!(!lines[0].contains(secret), "{lines:?}");
        // The prefixes are matched at the start only: an id that merely contains one is not routed.
        assert_eq!(
            route("xengine:1", Ok(json!(true)), Ok(json!(true))).len(),
            1
        );
        assert_eq!(route("Head:1", Ok(json!(true)), Ok(json!(true))).len(), 1);
    }

    #[test]
    fn a_refusing_owner_is_one_fixed_warning_that_never_holds_the_id() {
        let secret = "engine:SENTINEL-ack-3c9a";
        let lines = route(
            secret,
            Err("engine_dialog_displayed:bad-args".into()),
            Ok(json!(true)),
        );
        assert_eq!(lines.len(), 2, "{lines:?}");
        assert!(
            lines[1].starts_with("log Warning dialogDisplayed:"),
            "{lines:?}"
        );
        assert!(!lines[1].contains("SENTINEL"), "{lines:?}");
        let lines = route(
            "head:z",
            Ok(json!(true)),
            Err("steambridge_dialog_displayed:bad-args".into()),
        );
        assert_eq!(lines.len(), 2, "{lines:?}");
        assert!(
            lines[1].starts_with("log Warning dialogDisplayed:"),
            "{lines:?}"
        );
    }

    /// The real owners are `engine_dispatch::rpc_dialog_displayed` and `steambridge_dispatch::rpc_steambridge_dialog_displayed`, called
    /// in process with no renderer round trip.
    #[test]
    fn the_real_send_routes_to_the_two_in_process_owners() {
        let source = include_str!("app_shell_native.rs");
        let start = source
            .find("pub(crate) fn run_dialog_displayed(")
            .expect("run_dialog_displayed");
        let body = &source[start..];
        let end = body.find("\n}\n").expect("the end of the function");
        assert!(body[..end].contains("engine_dispatch::rpc_dialog_displayed"));
        assert!(body[..end].contains("steambridge_dispatch::rpc_steambridge_dialog_displayed"));
    }
}
