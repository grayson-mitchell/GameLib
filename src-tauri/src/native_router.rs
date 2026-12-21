//! The Rust native router (Phase 83, D-01..D-04, D-06, D-07): renderer channels the shell answers
//! itself instead of relaying to the sidecar.
//!
//! Ownership is exclusive. `sidecar_invoke` consults the router right after the allow-list
//! verdict; a hit is answered here on any outcome and the sidecar is never asked (D-04: no flag,
//! no error-driven fallback). The channel sets are generated from
//! `src/common/types/ipc/nativeChannels.json` into `ipc_contract.rs` (`NATIVE_INVOKE_CHANNELS`,
//! `NATIVE_SEND_CHANNELS`), and the tests below prove this router's keys equal those sets.
//!
//! Sends (Phase 83, D-02) go through one ordered queue per slice: `sidecar_send` runs on the main
//! thread, so [`NativeRouter::route_send`] only validates and enqueues, and one std worker thread
//! per slice (`native-send-<slice>`) runs the handlers in FIFO order. FIFO holds within a slice;
//! nothing is ordered across the native/sidecar boundary.
//!
//! Rejections reuse the markers the renderer already classifies: an off-list name gets
//! `IPC_INVALID_CHANNEL_MARKER` from `relay_channel_verdict`, bad args get
//! `IPC_INVALID_ARGS_MARKER` from [`invalid_args`] (D-03 as refined by research F3), so
//! `bootErrorSurface` never paints a native rejection as a fatal boot error.

use crate::app_shell_native;
use crate::clear_cache_native;
use crate::compat_native;
use crate::connectivity_native;
use crate::downloads_dispatch;
use crate::engine_dispatch;
use crate::files_native;
use crate::frontend_ready_native;
use crate::game_control_native;
use crate::game_native;
use crate::gog_native;
use crate::humble_dispatch;
use crate::import_native;
use crate::info_dispatch;
use crate::ipc_contract::{IPC_INVALID_ARGS, IPC_INVALID_ARGS_MARKER};
use crate::knownfix_dispatch;
use crate::launch_native;
use crate::legendary_native;
use crate::links_native;
use crate::log_dispatch;
use crate::log_upload::{self, PasteClient};
use crate::move_native;
use crate::native_handlers;
use crate::nile_native;
use crate::oauth_native;
use crate::quit_native;
use crate::refresh_native;
use crate::relay_commands::echo_channel;
use crate::reset_native;
use crate::runner_misc_native;
use crate::settings_native;
use crate::shortcuts_native;
use crate::sideload_dispatch;
use crate::signin_dispatch;
use crate::steam_bridge_native;
use crate::steaminstall_dispatch;
use crate::steamlaunch_dispatch;
use crate::steamsvc_dispatch;
use crate::store_embed_native;
use crate::store_native;
use crate::uninstall_native;
use crate::updates_native;
use crate::wine_dispatch;
use gamelib_core::emitter::FrontendEmitter;
use gamelib_core::paths::{LogTarget, Platform};
use gamelib_core::shutdown::{Registrant, Shutdown};
use gamelib_log::sanitize::RendererMessage;
use gamelib_log::Level;
use gamelib_store::host::StoreHost;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::future::Future;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::pin::Pin;
use std::sync::mpsc::{channel as mpsc_channel, Sender};
use std::sync::{Arc, Mutex};
use std::task::{Poll, Waker};
use std::thread;
use tauri::AppHandle;
use tauri_plugin_opener::OpenerExt;

/// Whether a native channel is request/response or fire-and-forget.
#[allow(dead_code)] // the send kind is wired by a later slice of this phase
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum NativeKind {
    Invoke,
    Send,
}

/// Where the log directory and the user-data directory are, for the handlers that resolve a log
/// file (Phase 84, D-08). `None` in [`NativeCtx`] when the shell has no home directory.
#[derive(Debug, Clone)]
pub(crate) struct LogPaths {
    pub(crate) platform: Platform,
    pub(crate) log_dir: String,
    pub(crate) user_data: String,
}

/// What a native handler can reach. Built once in `run_setup` and shared by every handler.
pub(crate) struct NativeCtx {
    pub(crate) host: Arc<dyn NativeHost>,
    pub(crate) log_paths: Option<LogPaths>,
    /// The one owner of the store files a native handler writes (`uploadedLogs`, D-09).
    pub(crate) store_host: Arc<StoreHost>,
    /// The push seam to the renderer (`logFileUploaded`).
    pub(crate) emitter: Arc<dyn FrontendEmitter>,
    /// The HTTP client for the paste service, shared by the upload and the delete handlers.
    pub(crate) paste: Arc<dyn PasteClient>,
    /// The app version, for the upload's User-Agent.
    pub(crate) app_version: String,
    /// The renderer's store reads and writes (85-16, 85-17): the user-data directory the boot opened
    /// its stores under.
    pub(crate) store_reads: store_native::StoreReads,
    /// The store slice's queue, set once by [`NativeRouter`]: the confirmed write goes through it so
    /// it is applied in send order with the fire-and-forget writes (B-WR-08). Empty until then.
    pub(crate) store_queue: std::sync::OnceLock<SliceQueue>,
    /// The settings slice's queue, set once by [`NativeRouter`]: a settings read queues a barrier on it so
    /// it is answered after the writes sent before it (98.1-07). Empty until then.
    pub(crate) settings_queue: std::sync::OnceLock<SliceQueue>,
    /// What the quit reads and ends (98.4-06): the `quit` send asks over these, so it needs no sidecar. Production is
    /// `DispatchQuitReads`; a test hands a fake.
    pub(crate) quit_reads: Arc<dyn quit_native::QuitReads>,
    /// The one quit in flight. Production shares the process's flight with the OS gestures (`quit_native::flight`); a test
    /// gets its own, so one test's accepted exit does not drop the next test's quit.
    pub(crate) quit_flight: Arc<quit_native::QuitFlight>,
    /// What a `gamelib://` link reads and launches (98.4-07): the library lookups, the settings reads and the launch. Production is
    /// `DispatchLinkHost`; a test hands a fake, so a link runs with no sidecar and no engine.
    pub(crate) link_host: Arc<dyn links_native::LinkHost>,
    /// What `frontendReady` reads and asks (98.4-09): the facts, the ready mark, the announce, the two settings and the VC probe's
    /// runner. Production is `DispatchReadyHost`; a test hands a recording fake, so the send runs with no sidecar.
    pub(crate) ready_host: Arc<dyn frontend_ready_native::ReadyHost>,
}

#[cfg(test)]
impl NativeCtx {
    /// A context for tests: no log paths unless given, an emitter that drops everything and a paste
    /// client that never reaches the network.
    pub(crate) fn for_tests(host: Arc<dyn NativeHost>, log_paths: Option<LogPaths>) -> NativeCtx {
        struct NullEmitter;
        impl FrontendEmitter for NullEmitter {
            fn emit(&self, _channel: &str, _args: Vec<Value>) {}
        }
        NativeCtx {
            host,
            log_paths,
            store_host: Arc::new(StoreHost::new()),
            emitter: Arc::new(NullEmitter),
            paste: Arc::new(log_upload::OfflinePaste),
            app_version: "0.0.0-test".to_string(),
            store_reads: store_native::StoreReads { config: None },
            store_queue: Default::default(),
            settings_queue: Default::default(),
            quit_reads: Arc::new(quit_native::IdleQuitReads),
            quit_flight: Arc::new(quit_native::QuitFlight::new()),
            link_host: Arc::new(links_native::NullLinkHost),
            ready_host: Arc::new(frontend_ready_native::RecordingReadyHost::new()),
        }
    }
}

/// What an async native invoke handler returns: the invoke's value or its error string.
pub(crate) type NativeFuture = Pin<Box<dyn Future<Output = Result<Value, String>> + Send>>;

/// A native invoke handler: the shared context and the positional args in, the future of the
/// invoke's value or its error string out. `sidecar_invoke` awaits it directly, so a handler that
/// blocks moves its own work off the async runtime: onto [`on_plain_thread`] when the work reaches
/// a crate port (the steamlaunch `ProcSpawner`, the steampoll and steamlib dispatch ops), onto
/// `spawn_blocking` for any other blocking work.
pub(crate) type InvokeHandler = fn(Arc<NativeCtx>, Vec<Value>) -> NativeFuture;

/// Runs `work` on one named plain `std` thread and awaits its answer.
///
/// Crate ports (the steamlaunch `ProcSpawner` and `FunnelFlights::wait`, the steampoll and steamlib
/// dispatch ops) drive their futures with a runtime of their own and refuse when a tokio runtime
/// context is current. Every Tauri blocking-pool worker carries one, so a read run there is refused
/// (`steamlaunch:nested-runtime`, `{op}:wrong-thread`). A plain thread carries none. The thread
/// holds no registrant of its own: the caller's `work` holds the op registry's registrant for
/// exactly as long as it runs (D-19), so exit cancels or waits for it within the one budget.
///
/// A thread that cannot start, a panic and a dropped answer are each an `Err` naming `name`.
pub(crate) async fn on_plain_thread<T, F>(name: &'static str, work: F) -> Result<T, String>
where
    F: FnOnce() -> T + Send + 'static,
    T: Send + 'static,
{
    let slot = Arc::new(Mutex::new(AnswerSlot {
        answer: None,
        waker: None,
        sender_gone: false,
    }));
    let sender = AnswerSender(Arc::clone(&slot));
    let spawned = thread::Builder::new()
        .name(name.to_string())
        .spawn(move || {
            let answer = catch_unwind(AssertUnwindSafe(work)).map_err(|_| format!("{name}: panic"));
            sender.send(answer);
        });
    if spawned.is_err() {
        return Err(format!("{name}: could not start a thread"));
    }
    std::future::poll_fn(move |cx| {
        let mut slot = slot.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(answer) = slot.answer.take() {
            return Poll::Ready(answer);
        }
        if slot.sender_gone {
            return Poll::Ready(Err(format!("{name}: the read did not finish")));
        }
        slot.waker = Some(cx.waker().clone());
        Poll::Pending
    })
    .await
}

/// The one-shot answer cell between [`on_plain_thread`]'s thread and its awaiting future (the shell has no
/// direct async-runtime dependency to take a oneshot channel from).
struct AnswerSlot<T> {
    answer: Option<Result<T, String>>,
    waker: Option<Waker>,
    sender_gone: bool,
}

/// The thread's half of the cell: sends once, and wakes the awaiting future when it is dropped, answered
/// or not, so a thread that dies without answering never leaves the future parked.
struct AnswerSender<T>(Arc<Mutex<AnswerSlot<T>>>);

impl<T> AnswerSender<T> {
    fn send(&self, answer: Result<T, String>) {
        self.0.lock().unwrap_or_else(|e| e.into_inner()).answer = Some(answer);
    }
}

impl<T> Drop for AnswerSender<T> {
    fn drop(&mut self) {
        let waker = {
            let mut slot = self.0.lock().unwrap_or_else(|e| e.into_inner());
            slot.sender_gone = true;
            slot.waker.take()
        };
        if let Some(waker) = waker {
            waker.wake();
        }
    }
}

/// A validated native send, decoded on the caller's thread and carried to its slice worker.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum SendPayload {
    /// `openExternalUrl`: a URL that passed the Phase 72 policy.
    Url(String),
    /// `logError` / `logInfo`: renderer text still to be sanitised and written.
    RendererLog {
        level: Level,
        message: RendererMessage,
    },
    /// `showLogFileInFolder`: a typed log destination, never a path.
    Reveal(LogTarget),
    /// `storeSet` / `storeDelete` (85-17): a renderer store write, its shape checked; the policy
    /// runs on the slice worker.
    StoreWrite(store_native::RendererWrite),
    /// `storeNew` (85-17): a store registration; the renderer's options are never used.
    StoreNew(store_native::StoreNew),
    /// `sidecar:store-set-checked` (B-WR-08): a confirmed write queued behind the earlier sends,
    /// answered through its reply slot. Built by the invoke handler, never by a send validator.
    StoreChecked(store_native::RendererWrite, CheckedReply),
    /// `copySystemInfoToClipboard` (88.1-10): no argument; the `info` slice worker reads the cached
    /// system information, formats it and writes the clipboard.
    CopySystemInfo,
    /// `logoutSteam` (90-15): no argument; the `steamsvc` slice worker starts the services' sign-out.
    SteamLogout,
    /// `logoutGOG` (92.1-13): no argument; the `gog` slice worker runs the crate's `gog_logout` to the end.
    GogLogout,
    /// `clearAchievementCache` (98.2-04): the app name; the `gog` slice worker forgets that game's cached achievements.
    GogClearAchievements(String),
    /// `clearCache` (98.2-23): whether to end with the dialog, and whether a version change sent it; the `app-shell` slice worker
    /// starts the clear, which runs on a thread of its own.
    ClearCache {
        show_dialog: bool,
        from_version_change: bool,
    },
    /// `abort` (98.2-04): the id to cancel; the `app-shell` slice worker offers it to the Rust owners of running work.
    Abort(String),
    /// `humbleDisconnect` (94-29): no argument; the `humble` slice worker wipes the session and the login
    /// webview's storage.
    HumbleDisconnect,
    /// `humbleStopLogin` (94-29): no argument; the `humble` slice worker cancels a sign-in watch silently.
    HumbleStopLogin,
    /// `addNewApp` (92.3-11): one sideload game info that passed the strict schema; the `sideload` slice worker adds it to the library.
    AddNewApp(Value),
    /// One of the download queue's four controls (93-17); the `downloads` slice worker hands it to the queue actor.
    Downloads(downloads_dispatch::QueueSend),
    /// `clipboardWriteText` (98-01): the text to write; the `app-shell` slice worker hands it to the host's `AppOp::ClipboardWrite`.
    ClipboardWrite(String),
    /// `openAppManagementSettings` (98-01): no argument; the `app-shell` slice worker opens the fixed macOS settings URL (macOS only).
    OpenAppManagementSettings,
    /// `openKofiPage` (98-05): no argument; the `app-shell` slice worker opens that page's fixed URL. A fixed page is named by its
    /// channel, never by an argument.
    OpenFixedPage(app_shell_native::FixedPage),
    /// `notify` (98-05): the title and body, both already length-checked; the `app-shell` slice shows them through the host's `AppOp::Notify`.
    Notify { title: String, body: String },
    /// `lock` (98-05): `true` holds a prevent-display-sleep lock, `false` a prevent-app-suspension lock.
    Lock(bool),
    /// `unlock` (98-05): no argument; releases both locks.
    Unlock,
    /// `relaunchApp` (98-05): no argument; the `app-shell` slice worker restarts the app through the host's `AppOp::Relaunch`.
    Relaunch,
    /// `quit` (98.4-06): no argument; the `app-shell` slice worker hands off to the Rust quit path, which asks and exits on a
    /// thread of its own.
    Quit,
    /// `frontendReady` (98.4-09): no argument; the `app-shell` slice worker hands the run to the `frontend-ready` thread.
    FrontendReady,
    /// `resetHeroic` (98.2-24): no argument; the `app-shell` slice worker starts `reset_native`, which returns at once.
    Reset,
    /// `dialogDisplayed` (98-06): the ack id the renderer echoes once an in-app dialog is on screen, already length-checked; the
    /// `app-shell` slice worker routes it by prefix to the engine's or the Steam bridge's handler in process.
    DialogDisplayed(String),
    /// `storeEmbedSetBounds` (98-07): the embed's rect, already checked and repacked into the one wire object the embed's bounds entry
    /// point reads; the `app-shell` slice worker hands it to the host's `AppOp::StoreEmbed`.
    StoreEmbedSetBounds(Vec<Value>),
    /// The files family's reveal sends (98-08): `showConfigFileInFolder`, already length-checked; the `app-shell` slice worker resolves
    /// the target and reveals it through the host.
    Files(files_native::FilesSend),
    /// The renderer's two connectivity sends (98-09): `connectivity-changed` carries one of the three status words and
    /// `set-connectivity-online` none; the `app-shell` slice worker hands either to the connectivity owner.
    Connectivity(connectivity_native::ConnectivitySend),
    /// `setGameMetadataOverride` (98-10): the app name and the override fields, already length-checked; the `app-shell` slice worker writes them
    /// through the in-process `info_overrides_set` and pushes `metadataChanged` with the whole map.
    GameMetadataOverride(game_native::MetadataOverrideWrite),
    /// `changeGameVersionPinnedStatus` (98-12): the app name, the runner word and the flag, already checked; the `app-shell` slice worker sets
    /// it through the runner's crate in process (GOG and Amazon), or says the runner has no pinning.
    GamePinned(game_native::PinnedWrite),
    /// `setSetting` (98.1-07): the sent object, shape-checked and kept whole (an absent `value` removes a key, a `null`
    /// one can be stored); the `settings` slice worker hands it to the one settings writer.
    SetSetting(Value),
    /// The no-op a settings read queues behind the writes sent before it (`settings_native::settings_barrier`). Built by
    /// the invoke handlers, never by a send validator.
    SettingsBarrier(CheckedReply),
    /// `changeTrayColor` (98.1-09): no argument; the `settings` slice worker applies the stored tray variant through the
    /// host's `AppOp::TraySetIcon`, after the writes sent before it.
    ChangeTrayColor,
    /// `changeLanguage` (98.1-09): the language, already length-checked; the `settings` slice worker stores it through the
    /// one settings writer and then empties the Epic game info cache.
    ChangeLanguage(String),
}

/// Where the store slice worker answers a confirmed write: a one-slot channel the invoke handler
/// awaits.
#[derive(Clone)]
pub(crate) struct CheckedReply(CheckedReplySlot);

/// The reply slot itself: taken once by whichever side answers first.
type CheckedReplySlot =
    Arc<std::sync::Mutex<Option<tauri::async_runtime::Sender<Result<bool, String>>>>>;

impl CheckedReply {
    pub(crate) fn new() -> (Self, tauri::async_runtime::Receiver<Result<bool, String>>) {
        let (tx, rx) = tauri::async_runtime::channel(1);
        (Self(Arc::new(std::sync::Mutex::new(Some(tx)))), rx)
    }

    /// Answers once; a second answer, or one nobody awaits, is dropped.
    pub(crate) fn send(&self, result: Result<bool, String>) {
        let taken = self.0.lock().unwrap_or_else(|e| e.into_inner()).take();
        if let Some(tx) = taken {
            let _ = tx.try_send(result);
        }
    }
}

impl std::fmt::Debug for CheckedReply {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("CheckedReply")
    }
}

impl PartialEq for CheckedReply {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
}

impl Eq for CheckedReply {}

/// A native send validator: positional args in, the validated payload or a fixed category literal
/// out. It is pure and bounded, so it runs on the caller's (main) thread.
pub(crate) type SendValidator = fn(&[Value]) -> Result<SendPayload, &'static str>;

/// What a native handler needs from the app. A trait so the router and its queue are tested with
/// a recording fake and no `AppHandle`.
pub(crate) trait NativeHost: Send + Sync + 'static {
    /// Hand `url` to the OS opener. It may block (on Windows `open_url` waits while the OS shows
    /// a dialog), so `native_handlers::open_external_url` calls it on its own short-lived thread
    /// and never on a slice worker (Pitfall 3, D-UAT-19).
    fn open_url(&self, url: String);

    /// Reveal `path` in the OS file manager. Like `open_url` it may block, so the real host runs it
    /// on a short-lived hand-off thread and never on a slice worker.
    fn reveal_path(&self, path: String);

    /// Run one app-touching operation (Phase 98, 98-01): the existing `rpc_*` body for `op`, over the
    /// real `AppHandle`. A handler that needs the app (the clipboard plugin, a window, the notifier)
    /// reaches it only through here, so the router and its tests run against a recording fake and no
    /// `AppHandle`. It may block, so callers run it on `tauri::async_runtime::spawn_blocking` (an
    /// invoke) or on the slice worker (a send), never on the main thread. The default body answers a
    /// fixed `app:not-ready` error, so a fake that never touches the app compiles unchanged.
    fn app_call(&self, op: AppOp, args: Vec<Value>) -> Result<Value, String> {
        let _ = (op, args);
        Err(APP_NOT_READY.to_string())
    }
}

/// The fixed answer of a host that cannot reach the app (the default of [`NativeHost::app_call`]).
pub(crate) const APP_NOT_READY: &str = "app:not-ready";

/// The app-touching operations a native handler may ask of its host (Phase 98, 98-01, T-98-01): a
/// closed set, one variant per existing `rpc_*` body, so a handler can reach no more of the app than
/// this list names. A new family adds its variant here and its arm in [`AppNativeHost::app_call`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum AppOp {
    /// `clipboard::rpc_clipboard_read_text`: no args, answers the clipboard text.
    ClipboardRead,
    /// `clipboard::rpc_clipboard_write_text`: one string arg, answers null.
    ClipboardWrite,
    /// `notification_show::show_notification` (98-05): two string args, the title and the body; answers the backend label.
    Notify,
    /// `app_lifecycle::rpc_app_relaunch` (98-05): no args; restarts the app and never returns when it works.
    Relaunch,
    /// `dialogs::rpc_dialog_open` (98-06): one options object; shows the OS open dialog and answers the picked path, or null when
    /// the person cancelled. It blocks until they choose, so it runs on the blocking pool.
    DialogOpen,
    /// The in-app store embed's own entry point for one channel (98-07): `store_embed::rpc_store_embed_*`, over the wire args
    /// `gamelib_app::store_embed::repack` built. It reaches the webview and the main window, so it runs on the blocking pool (an
    /// invoke) or the slice worker (the bounds send). The op is the channel itself: the closed set is `Channel::ALL`.
    StoreEmbed(StoreEmbedOp),
    /// `shell_open::shell_open_path` (98-08): one string arg, the path of an existing non-bundle directory; the OS opener opens it. The
    /// shell's own open policy re-checks it (Rust is authoritative). It may block on the OS, so callers run it on the slice worker.
    OpenPath,
    /// `tray::rpc_tray_set_icon` (98.1-09): one `{variant}` object, which swaps the tray image. It is posted to the main thread
    /// and not waited on, so a queued change never holds its slice against the exit path.
    TraySetIcon,
    /// `app_lifecycle::rpc_main_window_hide` (98.2-05): no args; hides GameLib for a Steam game's Play.
    HideMainWindow,
    /// `app_lifecycle::rpc_main_window_raise` (98.4-07): no args; brings GameLib forward (unminimizes, shows and focuses the main
    /// window, and clears the "hidden by GameLib" mark). A link that wants the person to see something raises first.
    RaiseMainWindow,
    /// `dialogs::rpc_dialog_message` (98.4-05): one `{ title, message, buttons }` object; shows the native message box and answers the
    /// index of the button pressed, or null when it was dismissed. It blocks until the person answers, so the quit runs it on its
    /// own thread and never a slice worker.
    DialogMessage,
    /// `app_lifecycle::rpc_app_exit` (98.4-05): no args; asks the shell to exit, through its one exit path. A relaunch in flight
    /// suppresses it.
    ExitApp,
    /// `login_window::rpc_humble_login_open` (98.4-10): `[url, visible, userAgent]`; opens a login window and answers its label. The
    /// sign-in capture opens a visible one. It waits on page-load replies, so callers run it off the main thread and off a slice worker.
    LoginWindowOpen,
    /// `login_window::rpc_humble_login_close` (98.4-10): `[label]`; closes the window and answers whether one existed.
    LoginWindowClose,
}

/// The ten store-embed entry points an [`AppOp::StoreEmbed`] may name (the pure crate's own closed channel set).
pub(crate) type StoreEmbedOp = gamelib_app::store_embed::Channel;

/// The real host: the opener plugin through the app handle.
pub(crate) struct AppNativeHost(pub(crate) AppHandle);

impl NativeHost for AppNativeHost {
    fn open_url(&self, url: String) {
        if self.0.opener().open_url(&url, None::<&str>).is_err() {
            // Fixed line: the URL is renderer-controlled (T-83-19).
            shell_eprintln!("[shell] native openExternalUrl: the OS opener failed");
        }
    }

    fn reveal_path(&self, path: String) {
        let app = self.0.clone();
        let spawned = thread::Builder::new()
            .name("native-reveal-path".to_string())
            .spawn(move || {
                if crate::shell_open::reveal_item(&app, &path).is_err() {
                    // Fixed line: the path is derived from renderer input (T-84-17).
                    shell_eprintln!("[shell] native showLogFileInFolder: the reveal failed");
                }
            });
        if spawned.is_err() {
            shell_eprintln!(
                "[shell] native showLogFileInFolder: could not start the reveal thread"
            );
        }
    }

    fn app_call(&self, op: AppOp, args: Vec<Value>) -> Result<Value, String> {
        match op {
            AppOp::ClipboardRead => crate::clipboard::rpc_clipboard_read_text(&self.0),
            AppOp::ClipboardWrite => crate::clipboard::rpc_clipboard_write_text(&args, &self.0),
            AppOp::Notify => crate::notification_show::show_notification(
                &self.0,
                args.first().and_then(Value::as_str),
                args.get(1).and_then(Value::as_str),
            )
            .map(Value::String),
            AppOp::Relaunch => crate::app_lifecycle::rpc_app_relaunch(&self.0),
            AppOp::DialogOpen => crate::dialogs::rpc_dialog_open(&args, &self.0),
            AppOp::StoreEmbed(op) => crate::store_embed_native::run_op(op, &args, &self.0),
            AppOp::OpenPath => crate::shell_open::shell_open_path(&self.0, &args),
            AppOp::HideMainWindow => crate::app_lifecycle::rpc_main_window_hide(&self.0),
            AppOp::RaiseMainWindow => crate::app_lifecycle::rpc_main_window_raise(&self.0),
            AppOp::DialogMessage => crate::dialogs::rpc_dialog_message(&args, &self.0),
            AppOp::ExitApp => crate::app_lifecycle::rpc_app_exit(&self.0),
            AppOp::LoginWindowOpen => crate::login_window::rpc_humble_login_open(&args, &self.0),
            AppOp::LoginWindowClose => crate::login_window::rpc_humble_login_close(&args, &self.0),
            AppOp::TraySetIcon => {
                let app = self.0.clone();
                self.0
                    .run_on_main_thread(move || {
                        if crate::tray::rpc_tray_set_icon(&args, &app).is_err() {
                            shell_eprintln!("[shell] tray_set_icon: the icon update failed");
                        }
                    })
                    .map(|()| Value::Null)
                    .map_err(|_| "tray_set_icon:not-posted".to_string())
            }
        }
    }
}

/// One queued native send: the channel it came in on and its validated payload.
pub(crate) struct NativeSendJob {
    pub(crate) channel: &'static str,
    pub(crate) payload: SendPayload,
}

/// A queued job plus, for a durable slice, the registrant its enqueue took.
type QueuedJob = (NativeSendJob, Option<Registrant>);

/// The FIFO hand-off to one slice's worker thread.
#[derive(Clone)]
pub(crate) struct SliceQueue {
    tx: Sender<QueuedJob>,
    /// Set for a slice whose jobs must not be lost at exit (B-WR-01): each enqueue holds a
    /// registrant under this name until its job has run.
    durable: Option<(Shutdown, &'static str)>,
}

impl SliceQueue {
    /// Queue `job`. Never waits on the handler; fails only if the worker thread is gone.
    pub(crate) fn enqueue(&self, job: NativeSendJob) -> Result<(), String> {
        // Taken before the send, so a worker that picks the job up at once can never release a
        // registrant that did not exist yet. A failed send drops it with the rejected job.
        let queued = self
            .durable
            .as_ref()
            .map(|(shutdown, name)| shutdown.register(name));
        self.tx
            .send((job, queued))
            .map_err(|rejected| format!("native send worker is gone: {}", rejected.0 .0.channel))
    }
}

/// Spawn the worker thread of `slice` under `shutdown` (the process-wide one in the app, a local
/// one in tests, so a test never cancels the global token).
///
/// One named std thread (`native-send-<slice>`), never a pool and never the main thread, so jobs
/// run in enqueue order (D-02). While a job runs the worker holds a shutdown `Registrant` named
/// after the slice; once the token is cancelled, queued jobs are dropped (D-14). The thread ends
/// when every sender is dropped; a parked std thread does not hold the process open.
#[cfg(test)]
pub(crate) fn spawn_slice_worker<H>(
    slice: &'static str,
    shutdown: Shutdown,
    handler: H,
) -> SliceQueue
where
    H: Fn(NativeSendJob) -> Result<(), String> + Send + 'static,
{
    spawn_slice_worker_with(slice, shutdown, false, handler)
}

/// [`spawn_slice_worker`] with the choice of what happens to a queued job at exit.
///
/// `durable` false is D-14's drop-on-cancel, right for log lines. `durable` true is for persisted
/// user state (the store slice, B-WR-01): every enqueue holds a registrant named `slice` until its
/// job has run, so the exit drain waits for the whole backlog, and a job queued before the token
/// was cancelled still runs after it. A job enqueued after the drain started is dropped like any
/// other, because by then exit no longer waits for it.
pub(crate) fn spawn_slice_worker_with<H>(
    slice: &'static str,
    shutdown: Shutdown,
    durable: bool,
    handler: H,
) -> SliceQueue
where
    H: Fn(NativeSendJob) -> Result<(), String> + Send + 'static,
{
    let (tx, rx) = mpsc_channel::<QueuedJob>();
    let token = shutdown.token();
    let held_shutdown = shutdown.clone();
    let spawned = thread::Builder::new()
        .name(format!("native-send-{slice}"))
        .spawn(move || {
            for (job, queued) in rx {
                // A durable job already holds the registrant that made the drain wait for it.
                if token.is_cancelled() && queued.is_none() {
                    continue;
                }
                let _held = shutdown.register(slice);
                let _queued = queued;
                let channel = job.channel;
                // A panicking handler must not kill the slice's only worker: every later send on
                // it would be silently lost. The slice name is all the log line carries.
                match catch_unwind(AssertUnwindSafe(|| handler(job))) {
                    Ok(Ok(())) => {}
                    Ok(Err(e)) => shell_eprintln!(
                        "[shell] native send failed: {} (slice {slice}): {e}",
                        echo_channel(channel)
                    ),
                    Err(_) => {
                        shell_eprintln!("[shell] native send handler panicked (slice {slice})")
                    }
                }
            }
        });
    if spawned.is_err() {
        // `rx` went down with the failed spawn, so every enqueue reports the worker as gone.
        shell_eprintln!("[shell] native send worker for slice {slice} could not start");
    }
    SliceQueue {
        tx,
        durable: durable.then_some((held_shutdown, slice)),
    }
}

/// One native send channel: the slice whose queue runs it and its validator.
struct SendRoute {
    slice: &'static str,
    validate: SendValidator,
}

/// Native channel ownership, keyed by channel name.
pub(crate) struct NativeRouter {
    ctx: Arc<NativeCtx>,
    invoke: HashMap<&'static str, InvokeHandler>,
    send: HashMap<&'static str, SendRoute>,
    queues: HashMap<&'static str, SliceQueue>,
}

/// The slice that owns `openExternalUrl` in `nativeChannels.json`.
const APP_SHELL_SLICE: &str = "app-shell";

/// The slice that owns the logger channels in `nativeChannels.json` (Phase 84): one FIFO worker,
/// so renderer log lines reach the log in send order and never run on the main thread.
const LOGGER_SLICE: &str = "logger";

/// The slice that owns the store channels in `nativeChannels.json` (Phase 85): the renderer's store
/// writes are applied in send order, one at a time, off the main thread (a write is a persist).
const STORE_SLICE: &str = "store";

/// The slice that owns the leaf information channels in `nativeChannels.json` (Phase 86): the invoke
/// handlers run the `gamelib-info` op on the blocking pool. Since 88.1-10 it has one send,
/// `copySystemInfoToClipboard`, so it has a FIFO worker too (a copy waits for the earlier one).
pub(crate) const INFO_SLICE: &str = "info";

/// The slice that owns the wine channels in `nativeChannels.json` (Phase 87): invoke channels only,
/// so it has no send queue; the handler runs the `gamelib-wine` op on the blocking pool. Named here,
/// with the other slices, for the manifest-slice test.
#[cfg_attr(not(test), allow(dead_code))]
pub(crate) const WINE_SLICE: &str = "wine";

/// The slice that owns the engine channels in `nativeChannels.json` (Phase 87): invoke channels only,
/// so it has no send queue; the handler runs the `gamelib-engine` op on the blocking pool. Named here,
/// with the other slices, for the manifest-slice test.
#[cfg_attr(not(test), allow(dead_code))]
pub(crate) const ENGINE_SLICE: &str = "engine";

/// The slice that owns the known-fix channels in `nativeChannels.json` (Phase 88): invoke channels only,
/// so it has no send queue; the handler runs the `gamelib-knownfix` op on the blocking pool. Named here,
/// with the other slices, for the manifest-slice test.
#[cfg_attr(not(test), allow(dead_code))]
pub(crate) const KNOWNFIX_SLICE: &str = "knownfix";

/// The slice that owns the Humble channels in `nativeChannels.json` (Phase 94, 94-13 and 94-29): the invoke
/// handlers run the `gamelib-humble` op on the blocking pool. It has two sends, `humbleDisconnect` and
/// `humbleStopLogin`, so it has a FIFO worker too: a stop-login queued behind a disconnect runs after the
/// wipe, which is the order the renderer fired them in.
pub(crate) const HUMBLE_SLICE: &str = "humble";

/// The slice that owns Epic's sign-in state reads in `nativeChannels.json` (Phase 91.1, 91.1-20, D-22): `isLoggedIn`,
/// `getUserInfo` and `getEpicGamesStatus`, answered from Rust over the installed `LegendaryCtx`. Invoke channels only, so
/// it has no send queue (a send added by a later plan adds the FIFO worker to the list below). Named here, with the
/// other invoke-only slices, for the manifest-slice test.
#[cfg_attr(not(test), allow(dead_code))]
pub(crate) const LEGENDARY_SLICE: &str = "legendary";

/// The slice that owns the GOG-only channels that need no GOG library state in `nativeChannels.json` (Phase 92.1, 92.1-04,
/// D-21): `getGogdlVersion`, `getGOGLinuxInstallersLangs`, `getPrivateBranchPassword`, `setPrivateBranchPassword` and
/// `getGogDiscounts`, answered from Rust over the installed `GogCtx`; and (92.1-09) the three that read the Rust GOG library: `syncGOGSaves`,
/// `getAvailableCyberpunkMods` and `setCyberpunkModConfig`; and (92.1-13) the sign-in, `authGOG`. It has one send, `logoutGOG`, so it has a
/// FIFO worker too (a sign-out waits for the earlier one).
pub(crate) const GOG_SLICE: &str = "gog";

/// The slice that owns the Amazon-only channels in `nativeChannels.json` (Phase 92.3, 92.3-15, D-21): the sign-in window's data, the
/// sign-in, sign-out and stored-account reads and the nile version, answered from Rust over the installed `NileCtx`. Invoke channels
/// only, so it has no send queue (Amazon's sign-out is an invoke, as the renderer awaits it).
#[cfg_attr(not(test), allow(dead_code))]
pub(crate) const NILE_SLICE: &str = "nile";

/// The slice that owns the Steam sign-in, redeem, identity, client-setup and synced-at channels in
/// `nativeChannels.json` (Phase 90, 90-15): the invoke handlers drive the installed `gamelib-steamsvc` services on
/// the async runtime (never `block_on`, P-06). It has one send, `logoutSteam`, so it has a FIFO worker too (a sign-out
/// waits for the earlier one).
pub(crate) const STEAMSVC_SLICE: &str = "steamsvc";

/// The slice that owns the sideload library's renderer channels in `nativeChannels.json` (Phase 92.3, 92.3-11): one send, `addNewApp`,
/// so it has a FIFO worker and no invoke channel. The worker runs the `gamelib-sideload` op to the end (store first, then the
/// shortcuts), so two adds run in the order the renderer sent them.
pub(crate) const SIDELOAD_SLICE: &str = "sideload";

/// The slice that owns the download manager's renderer channels in `nativeChannels.json` (Phase 93, 93-17): the three invokes
/// `install`, `updateGame` and `getDMQueueInformation`, and four sends on one durable FIFO worker, so a pause, resume, cancel
/// or removal the renderer has sent is delivered to the queue actor before an exit, in the order it was sent.
pub(crate) const DOWNLOADS_SLICE: &str = "downloads";

/// The slice that owns the Steam install path's renderer reads in `nativeChannels.json` (Phase 90.1,
/// 90.1-20, D-06): invoke channels only, so it has no send queue; each handler runs its
/// `gamelib-steaminstall` read on the blocking pool over the installed install context. Named here, with
/// the other slices, for the manifest-slice test.
#[cfg_attr(not(test), allow(dead_code))]
pub(crate) const STEAMINSTALL_SLICE: &str = "steaminstall";

/// The slice that owns the Steam launch path's renderer reads and the adoption note's actions in
/// `nativeChannels.json` (Phase 90.2, 90.2-22, D-06): invoke channels only, so it has no send queue; each handler
/// runs its `gamelib-steamlaunch` read on the blocking pool over the installed launch path. Named here, with the
/// other slices, for the manifest-slice test.
#[cfg_attr(not(test), allow(dead_code))]
pub(crate) const STEAMLAUNCH_SLICE: &str = "steamlaunch";

/// The slice that owns the settings channels in `nativeChannels.json` (Phase 98.1, 98.1-07): the `setSetting` send and the
/// settings reads. One durable FIFO worker, so a write the renderer has sent is applied before an exit, in the order it was
/// sent, and a read queued behind it answers the written value.
pub(crate) const SETTINGS_SLICE: &str = "settings";

/// The slice that owns the shortcut channels in `nativeChannels.json` (Phase 98.1, 98.1-15): invoke channels only, so
/// it has no send queue; the handlers build the input and run the `gamelib-shortcuts` op off the router's worker.
/// Named here, with the other slices, for the manifest-slice test.
#[cfg_attr(not(test), allow(dead_code))]
pub(crate) const SHORTCUTS_SLICE: &str = "shortcuts";

/// Run one queued send on its slice worker: the channel picks the handler.
fn run_send_job(ctx: &Arc<NativeCtx>, job: NativeSendJob) -> Result<(), String> {
    match (job.channel, job.payload) {
        ("openExternalUrl" | "openWebviewPage", SendPayload::Url(url)) => {
            native_handlers::open_external_url(&ctx.host, url)
        }
        ("logError" | "logInfo", SendPayload::RendererLog { level, message }) => {
            log_dispatch::log_from_renderer(level, &message);
            Ok(())
        }
        ("showLogFileInFolder", SendPayload::Reveal(target)) => {
            log_dispatch::show_log_file(ctx, &target);
            Ok(())
        }
        (
            channel @ (store_native::STORE_SET_CHANNEL | store_native::STORE_DELETE_CHANNEL),
            SendPayload::StoreWrite(write),
        ) => {
            store_native::run_send_write(ctx, channel, &write);
            Ok(())
        }
        (store_native::STORE_SET_CHECKED_CHANNEL, SendPayload::StoreChecked(write, reply)) => {
            reply.send(store_native::set_checked_blocking(
                &ctx.store_host,
                &ctx.store_reads,
                &write,
            ));
            Ok(())
        }
        (store_native::STORE_NEW_CHANNEL, SendPayload::StoreNew(new)) => {
            store_native::run_store_new(ctx, &new);
            Ok(())
        }
        ("copySystemInfoToClipboard", SendPayload::CopySystemInfo) => {
            info_dispatch::copy_system_info_to_clipboard();
            Ok(())
        }
        ("logoutSteam", SendPayload::SteamLogout) => steamsvc_dispatch::steam_logout(),
        ("logoutGOG", SendPayload::GogLogout) => gog_native::logout_gog(),
        ("clearAchievementCache", SendPayload::GogClearAchievements(app)) => {
            gog_native::clear_achievement_cache(&app)
        }
        ("abort", SendPayload::Abort(id)) => app_shell_native::run_abort(&id),
        (
            "clearCache",
            SendPayload::ClearCache {
                show_dialog,
                from_version_change,
            },
        ) => {
            clear_cache_native::clear_cache_in_process(show_dialog, from_version_change);
            Ok(())
        }
        ("humbleDisconnect", SendPayload::HumbleDisconnect) => {
            humble_dispatch::disconnect(ctx, Vec::new())
        }
        ("humbleStopLogin", SendPayload::HumbleStopLogin) => {
            humble_dispatch::stop_login(ctx, Vec::new())
        }
        ("addNewApp", SendPayload::AddNewApp(game)) => sideload_dispatch::add_new_app(game),
        (
            "removeFromDMQueue"
            | "pauseCurrentDownload"
            | "resumeCurrentDownload"
            | "cancelDownload",
            SendPayload::Downloads(send),
        ) => downloads_dispatch::run_send(send),
        ("clipboardWriteText", SendPayload::ClipboardWrite(text)) => {
            app_shell_native::run_clipboard_write_text(&ctx.host, text)
        }
        ("openAppManagementSettings", SendPayload::OpenAppManagementSettings) => {
            app_shell_native::run_open_app_management_settings(&ctx.host)
        }
        (
            "openLoginPage" | "openKofiPage" | "openWinePrefixFAQ" | "openSidInfoPage",
            SendPayload::OpenFixedPage(page),
        ) => app_shell_native::run_open_fixed_page(&ctx.host, page),
        ("notify", SendPayload::Notify { title, body }) => {
            app_shell_native::run_notify(&ctx.host, title, body)
        }
        ("lock", SendPayload::Lock(playing)) => app_shell_native::run_lock(playing),
        ("unlock", SendPayload::Unlock) => app_shell_native::run_unlock(),
        ("dialogDisplayed", SendPayload::DialogDisplayed(ack_id)) => {
            app_shell_native::run_dialog_displayed(&ack_id)
        }
        ("storeEmbedSetBounds", SendPayload::StoreEmbedSetBounds(wire)) => {
            store_embed_native::run_set_bounds(&ctx.host, wire)
        }
        (
            "openFolder" | "showConfigFileInFolder" | "showItemInFolder",
            SendPayload::Files(send),
        ) => files_native::run_send(ctx, send),
        ("connectivity-changed" | "set-connectivity-online", SendPayload::Connectivity(send)) => {
            connectivity_native::run_send(send)
        }
        ("setGameMetadataOverride", SendPayload::GameMetadataOverride(write)) => {
            game_native::run_set_game_metadata_override(ctx, &write)
        }
        ("changeGameVersionPinnedStatus", SendPayload::GamePinned(write)) => {
            game_native::run_change_pinned_status(&write)
        }
        ("relaunchApp", SendPayload::Relaunch) => {
            app_shell_native::run_relaunch_app(&ctx.host, crate::app_lifecycle::relaunch_latch())
        }
        ("quit", SendPayload::Quit) => quit_native::run_quit_send(ctx),
        ("frontendReady", SendPayload::FrontendReady) => {
            frontend_ready_native::on_frontend_ready(ctx)
        }
        ("resetHeroic", SendPayload::Reset) => reset_native::reset_in_process(Arc::clone(ctx)),
        ("setSetting", SendPayload::SetSetting(request)) => {
            settings_native::run_set_setting(ctx, request)
        }
        ("changeLanguage", SendPayload::ChangeLanguage(language)) => {
            settings_native::run_change_language(&language)
        }
        ("changeTrayColor", SendPayload::ChangeTrayColor) => {
            settings_native::run_change_tray_color(ctx)
        }
        (settings_native::SETTINGS_BARRIER_JOB, SendPayload::SettingsBarrier(reply)) => {
            reply.send(Ok(true));
            Ok(())
        }
        (other, _) => Err(format!(
            "no native send handler for {}",
            echo_channel(other)
        )),
    }
}

/// The line a rejected native send leaves behind: the channel name only, never an argument
/// (D-03, T-34.6-16-02, T-84-17).
pub(crate) fn rejection_line(channel: &str) -> String {
    format!("[shell] native send rejected: {}", echo_channel(channel))
}

impl NativeRouter {
    pub(crate) fn new(ctx: Arc<NativeCtx>) -> Self {
        Self::with_shutdown(ctx, gamelib_core::shutdown::global().clone())
    }

    pub(crate) fn with_shutdown(ctx: Arc<NativeCtx>, shutdown: Shutdown) -> Self {
        let mut invoke: HashMap<&'static str, InvokeHandler> = HashMap::new();
        invoke.insert("getHeroicVersion", native_handlers::get_heroic_version);
        // Phase 98 (98-01): the renderer's clipboard read, answered by the `app-shell` slice through the host's `AppOp::ClipboardRead`
        // (the clipboard plugin on the blocking pool). The sidecar no longer registers it (one owner).
        invoke.insert("clipboardReadText", app_shell_native::clipboard_read_text);
        // Phase 98 (98-01): the rest of the app shell's pass-throughs, the same slice: the clipboard write and the macOS App Management
        // settings link are sends (the renderer fires them and awaits nothing), the CPU count and the App Management probe are
        // invokes. The sidecar no longer registers any of them (one owner).
        invoke.insert("getMaxCpus", app_shell_native::get_max_cpus);
        invoke.insert(
            "getAppManagementStatus",
            app_shell_native::get_app_management_status,
        );
        // Phase 98.4 (98.4-09, D-08): the Manage Accounts background, the changelog entry and the (empty) releases list. The
        // sidecar no longer registers them (one owner).
        invoke.insert("getLoginBackground", app_shell_native::get_login_background);
        invoke.insert(
            "getCurrentChangelog",
            app_shell_native::get_current_changelog,
        );
        invoke.insert("getLatestReleases", app_shell_native::get_latest_releases);
        // Phase 98.4 (98.4-10, D-08): the Epic, GOG and Amazon sign-in capture, over `gamelib_app::oauth_capture`. A native invoke has no
        // transport timeout, so the person's five minutes are the capture's own deadline. The sidecar no longer registers it.
        invoke.insert("oauthCaptureLogin", oauth_native::capture);
        // Phase 98 (98-06): the renderer's open-file dialog, shown by the host's `AppOp::DialogOpen` on the blocking pool. A native invoke
        // has no transport bound, so it needs no `LONG_RUNNING_CHANNELS` entry. The sidecar no longer registers it (one owner).
        invoke.insert("openDialog", app_shell_native::open_dialog);
        // Phase 98 (98-07): the in-app store embed's renderer channels, answered by `store_embed_native` over the host's
        // `AppOp::StoreEmbed` on the blocking pool. The sidecar no longer registers them (one owner).
        invoke.insert("storeEmbedOpen", store_embed_native::store_embed_open);
        invoke.insert("storeEmbedHide", store_embed_native::store_embed_hide);
        // Phase 98 (98-08): the files family's existence check, answered by `files_native` on the blocking pool. The sidecar no longer
        // registers it (one owner).
        invoke.insert("pathExists", files_native::path_exists);
        // Phase 98.1 (98.1-10): the compatibility marks, answered by `compat_native` over `gamelib-launch`'s runs-for-me record. The
        // sidecar no longer registers it (one owner).
        invoke.insert("getRunsForMeMap", compat_native::get_runs_for_me_map);
        invoke.insert("setRunsForMe", compat_native::set_runs_for_me);
        invoke.insert("getCrossoverIndex", compat_native::get_crossover_index);
        // Phase 98.1 (98.1-11): the game page's runner facts, answered by `runner_misc_native` over the runners' crates. The sidecar no
        // longer registers them (one owner).
        invoke.insert(
            "getPlaytimeFromRunner",
            runner_misc_native::get_playtime_from_runner,
        );
        invoke.insert(
            "getLegendaryVersion",
            runner_misc_native::get_legendary_version,
        );
        invoke.insert("syncSaves", runner_misc_native::sync_saves);
        invoke.insert("getAchievements", runner_misc_native::get_achievements);
        // Phase 98 (98-09): the renderer's connectivity pull, the last push the Rust connectivity owner made. The sidecar no longer
        // registers it (one owner).
        invoke.insert(
            "get-connectivity-status",
            connectivity_native::get_connectivity_status,
        );
        invoke.insert("checkDiskSpace", files_native::check_disk_space);
        // Phase 98 (98-10): the game page's info for every runner, with the metadata overrides attached in process, answered by
        // `game_native` over the runners' libraries and the Steam library owner. The sidecar no longer registers it (one owner).
        invoke.insert("getGameInfo", game_native::get_game_info);
        // Phase 98 (98-11): the game page's description, requirements and store link, answered by `game_native` over the runners' crates
        // (Epic, GOG), their libraries (Amazon, Steam) and the canned sideload answer. The sidecar no longer registers it.
        invoke.insert("getExtraInfo", game_native::get_extra_info);
        // Phase 98 (98-11): a runner's install info (Epic, GOG and Amazon read it in their crate; a sideloaded or Steam title has none),
        // answered by `game_native` off the router's worker. `getInstallInfo` left `LONG_RUNNING_CHANNELS` with its sidecar handler.
        invoke.insert("getInstallInfo", game_native::get_install_info);
        // Phase 98 (98-11): the launch-option picker's list, answered by `game_native` (Epic and GOG read it in their crate), with a basic
        // Default named in the user's language in front of a non-empty list that has none.
        invoke.insert("getLaunchOptions", game_native::get_launch_options);
        // Phase 98 (98-12): whether a game runs as it is on this host (Steam from its metadata, the others from their install platform), whether
        // it is installed with its files on disk, and the install path change (Epic and Amazon record it through their crate), answered by
        // `game_native`. `changeInstallPath` left `LONG_RUNNING_CHANNELS` with its sidecar handler.
        invoke.insert("isNative", game_native::is_native);
        invoke.insert("isGameAvailable", game_native::is_game_available);
        invoke.insert("changeInstallPath", game_native::change_install_path);
        // Phase 98.2 (98.2-11): the renderer's uninstall, `uninstall_native` over `gamelib_app::uninstall`. It deletes files; the
        // sidecar no longer registers it (one owner).
        invoke.insert("uninstall", uninstall_native::uninstall);
        // Phase 98.2 (98.2-22): the renderer's update check, `updates_native` over `gamelib_app::updates`; it can queue
        // unattended updates. The sidecar no longer registers it (one owner).
        invoke.insert("checkGameUpdates", updates_native::check_game_updates);
        // Phase 98.2 (98.2-20): the renderer's move of an installed game, `move_native` over `gamelib_app::move_game`. It
        // moves and deletes files; the sidecar no longer registers it (one owner).
        invoke.insert("moveInstall", move_native::move_install);
        // Phase 98.3 (98.3-08): the renderer's Verify for every store, `game_control_native` over `gamelib_app::repair`. It
        // rewrites a game's files; the sidecar no longer registers it (one owner).
        invoke.insert("repair", game_control_native::repair);
        // Phase 98.3 (98.3-10): the renderer's Stop for every store, `game_control_native` over `gamelib_app::kill`. It
        // signals processes; the sidecar no longer registers it (one owner).
        invoke.insert("kill", game_control_native::kill);
        // Phase 98.2 (98.2-16): the renderer's library refresh, `refresh_native` over `gamelib_app::refresh`. The sidecar no
        // longer registers it (one owner).
        invoke.insert("refreshLibrary", refresh_native::refresh_library);
        // Phase 98.2 (98.2-13): the renderer's import of a game already on disk, `import_native` over `gamelib_app::import`.
        // The sidecar no longer registers it (one owner).
        invoke.insert("importGame", import_native::import_game);
        invoke.insert("storeEmbedShow", store_embed_native::store_embed_show);
        invoke.insert("storeEmbedClose", store_embed_native::store_embed_close);
        invoke.insert("storeEmbedBack", store_embed_native::store_embed_back);
        invoke.insert("storeEmbedForward", store_embed_native::store_embed_forward);
        invoke.insert("storeEmbedReload", store_embed_native::store_embed_reload);
        invoke.insert(
            "storeEmbedNavigate",
            store_embed_native::store_embed_navigate,
        );
        invoke.insert(
            "storeEmbedTakeNavEvents",
            store_embed_native::store_embed_take_nav_events,
        );
        // Phase 92.3 (92.3-14): this launch's sign-in probe outcomes, a pure getter over the shell's sign-in owner (slice `signin`).
        // The sidecar no longer registers it.
        invoke.insert(
            "getSignInProbeOutcomes",
            signin_dispatch::get_sign_in_probe_outcomes,
        );
        // Phase 92.3 (92.3-11): the save-sync dialog's default save location, answered for every runner by the `app-shell` slice: legendary and
        // GOG over their crates' ops (the Documents folder the shell reads itself), every other runner `''`. The sidecar no longer registers it.
        invoke.insert("getDefaultSavePath", native_handlers::get_default_save_path);
        // Quick 261220-gt0: the install dialog's "Installed" figure, the on-disk size of the folder Delete Files would remove,
        // answered by the `app-shell` slice. The sidecar never registered it.
        invoke.insert(
            "getInstallFolderSize",
            native_handlers::get_install_folder_size,
        );
        let mut send: HashMap<&'static str, SendRoute> = HashMap::new();
        send.insert(
            "openExternalUrl",
            SendRoute {
                slice: APP_SHELL_SLICE,
                validate: native_handlers::parse_open_external_url,
            },
        );
        send.insert(
            "clipboardWriteText",
            SendRoute {
                slice: APP_SHELL_SLICE,
                validate: app_shell_native::parse_clipboard_write_text,
            },
        );
        send.insert(
            "openAppManagementSettings",
            SendRoute {
                slice: APP_SHELL_SLICE,
                validate: app_shell_native::parse_open_app_management_settings,
            },
        );
        // Phase 98 (98-05): the fixed-page link sends of the `app-shell` slice. The sidecar no longer registers them (one owner).
        send.insert(
            "openLoginPage",
            SendRoute {
                slice: APP_SHELL_SLICE,
                validate: app_shell_native::parse_open_login_page,
            },
        );
        send.insert(
            "openKofiPage",
            SendRoute {
                slice: APP_SHELL_SLICE,
                validate: app_shell_native::parse_open_kofi_page,
            },
        );
        send.insert(
            "openWinePrefixFAQ",
            SendRoute {
                slice: APP_SHELL_SLICE,
                validate: app_shell_native::parse_open_wine_prefix_faq,
            },
        );
        send.insert(
            "openSidInfoPage",
            SendRoute {
                slice: APP_SHELL_SLICE,
                validate: app_shell_native::parse_open_sid_info_page,
            },
        );
        // `openWebviewPage` takes one URL and applies the SAME validator and opener as `openExternalUrl` (T-98-10): one URL policy.
        send.insert(
            "openWebviewPage",
            SendRoute {
                slice: APP_SHELL_SLICE,
                validate: native_handlers::parse_open_external_url,
            },
        );
        send.insert(
            "notify",
            SendRoute {
                slice: APP_SHELL_SLICE,
                validate: app_shell_native::parse_notify,
            },
        );
        send.insert(
            "lock",
            SendRoute {
                slice: APP_SHELL_SLICE,
                validate: app_shell_native::parse_lock,
            },
        );
        send.insert(
            "unlock",
            SendRoute {
                slice: APP_SHELL_SLICE,
                validate: app_shell_native::parse_unlock,
            },
        );
        send.insert(
            "relaunchApp",
            SendRoute {
                slice: APP_SHELL_SLICE,
                validate: app_shell_native::parse_relaunch_app,
            },
        );
        // Phase 98.4 (98.4-06): the renderer's Quit button, console mode and Ctrl+Q; one quit path with the OS gestures.
        send.insert(
            "quit",
            SendRoute {
                slice: APP_SHELL_SLICE,
                validate: app_shell_native::parse_quit,
            },
        );
        // Phase 98.4 (98.4-09): the renderer's "my listeners are up" handshake and the boot work behind it.
        send.insert(
            "frontendReady",
            SendRoute {
                slice: APP_SHELL_SLICE,
                validate: app_shell_native::parse_frontend_ready,
            },
        );
        // Phase 98.2 (98.2-24): Reset GameLib, `reset_native` over temp-dir-tested `reset_with`. It deletes app data and
        // restarts; the sidecar no longer registers it (one owner).
        send.insert(
            "resetHeroic",
            SendRoute {
                slice: APP_SHELL_SLICE,
                validate: reset_native::parse_reset,
            },
        );
        // Phase 98 (98-06): the renderer's "this dialog is on screen" echo, routed in process by ack-id prefix. The sidecar no longer
        // registers it (one owner).
        send.insert(
            "dialogDisplayed",
            SendRoute {
                slice: APP_SHELL_SLICE,
                validate: app_shell_native::parse_dialog_displayed,
            },
        );
        // Phase 98 (98-07): the store embed's bounds courier, fired on every `ResizeObserver` tick. A send, never an invoke: a pending
        // promise per tick would pile up. The sidecar no longer registers it (one owner).
        send.insert(
            "storeEmbedSetBounds",
            SendRoute {
                slice: APP_SHELL_SLICE,
                validate: store_embed_native::parse_set_bounds,
            },
        );
        // Phase 98 (98-08): the files family's reveal and open sends. The sidecar no longer registers them (one owner).
        send.insert(
            "openFolder",
            SendRoute {
                slice: APP_SHELL_SLICE,
                validate: files_native::parse_open_folder,
            },
        );
        send.insert(
            "showConfigFileInFolder",
            SendRoute {
                slice: APP_SHELL_SLICE,
                validate: files_native::parse_show_config_file,
            },
        );
        send.insert(
            "showItemInFolder",
            SendRoute {
                slice: APP_SHELL_SLICE,
                validate: files_native::parse_show_item,
            },
        );
        // Phase 98 (98-10): the per-game metadata override write, answered by `game_native` (the in-process override ops, then the
        // `metadataChanged` push). The sidecar no longer registers it (one owner).
        send.insert(
            "setGameMetadataOverride",
            SendRoute {
                slice: APP_SHELL_SLICE,
                validate: game_native::parse_set_game_metadata_override,
            },
        );
        // Phase 98 (98-12): the version-pinned flag, set through the GOG and Amazon crates in process. The sidecar no longer registers it
        // (one owner).
        send.insert(
            "changeGameVersionPinnedStatus",
            SendRoute {
                slice: APP_SHELL_SLICE,
                validate: game_native::parse_change_pinned_status,
            },
        );
        // Phase 98 (98-09): the renderer's two connectivity sends, handed to the Rust connectivity owner. The sidecar no longer registers
        // them (one owner).
        send.insert(
            "connectivity-changed",
            SendRoute {
                slice: APP_SHELL_SLICE,
                validate: connectivity_native::parse_connectivity_changed,
            },
        );
        send.insert(
            "set-connectivity-online",
            SendRoute {
                slice: APP_SHELL_SLICE,
                validate: connectivity_native::parse_set_connectivity_online,
            },
        );
        send.insert(
            "logError",
            SendRoute {
                slice: LOGGER_SLICE,
                validate: log_dispatch::parse_log_error,
            },
        );
        send.insert(
            "logInfo",
            SendRoute {
                slice: LOGGER_SLICE,
                validate: log_dispatch::parse_log_info,
            },
        );
        send.insert(
            "showLogFileInFolder",
            SendRoute {
                slice: LOGGER_SLICE,
                validate: log_dispatch::parse_show_log_file,
            },
        );
        // Phase 86 (86-08, D-17): the renderer's Remove-from-recent, run by the `info` slice. The
        // sidecar no longer registers it, so the channel has exactly one owner.
        invoke.insert("removeRecent", info_dispatch::remove_recent);
        // Phase 86 (86-10, D-17): the renderer's override reads, served from the StoreHost by the
        // `info` slice. The sidecar no longer registers `getAllGameOverrides`, so it has one owner.
        invoke.insert("getAllGameOverrides", info_dispatch::get_all_game_overrides);
        invoke.insert(
            "getGameMetadataOverride",
            info_dispatch::get_game_metadata_override,
        );
        // Phase 86 (86-12, D-17): the anti-cheat badge lookup, served from `areweanticheatyet.json`
        // by the `info` slice. The sidecar no longer registers `getAnticheatInfo`.
        invoke.insert("getAnticheatInfo", info_dispatch::get_anticheat_info);
        // Phase 86 (86-15, D-17): the SteamGridDB title search, run by the `info` slice with the key
        // from the Keychain owner. The sidecar no longer registers any of the five `steamgriddb.*` channels.
        invoke.insert("steamgriddb.getGrids", info_dispatch::steamgrid_grids);
        invoke.insert("steamgriddb.getHeroes", info_dispatch::steamgrid_heroes);
        invoke.insert("steamgriddb.hasApiKey", info_dispatch::steamgrid_has_key);
        invoke.insert("steamgriddb.searchGame", info_dispatch::steamgrid_search);
        invoke.insert("steamgriddb.setApiKey", info_dispatch::steamgrid_set_key);
        // Phase 86 (86-16, D-17): the IsThereAnyDeal store search, run by the `info` slice over the
        // ITAD caches with the key from the Keychain owner. The sidecar no longer registers
        // `searchStores`.
        invoke.insert("searchStores", info_dispatch::search_stores);
        // Phase 86 (86-22, D-17): the game page's wiki block, computed by the `info` slice over the
        // `wikigameinfo` cache. The sidecar no longer registers `getWikiGameInfo`.
        invoke.insert("getWikiGameInfo", info_dispatch::get_wiki_game_info);
        // Phase 86 (86-16, D-17): the deal list for one game and the Steam app id to ITAD game id
        // lookup, run by the same `info` slice. The sidecar no longer registers them.
        invoke.insert("getStoreSearchDeals", info_dispatch::get_store_search_deals);
        invoke.insert("getItadSteamGids", info_dispatch::get_itad_steam_gids);
        // Phase 86 (86-16, D-17): the optional ITAD user key (status as two booleans, and the
        // write), over the Keychain owner. The sidecar no longer registers `itad.*`.
        invoke.insert("itad.getKeyStatus", info_dispatch::itad_get_key_status);
        invoke.insert("itad.setApiKey", info_dispatch::itad_set_api_key);
        // Phase 87 (87-17, D-14): the renderer's runtime check, run by the `wine` slice over the lutris
        // list and `<tools>/runtimes/<name>/current_version`. The sidecar no longer registers
        // `isRuntimeInstalled`.
        invoke.insert("isRuntimeInstalled", wine_dispatch::is_runtime_installed);
        // Phase 87 (87-18, D-14): the renderer's runtime download, the same slice and decode. The
        // sidecar no longer registers `downloadRuntime` (one owner, D-06).
        invoke.insert("downloadRuntime", wine_dispatch::download_runtime);
        // Phase 87 (87-20, D-14): the renderer's wine-list refresh, the same slice. The sidecar no
        // longer registers `refreshWineVersionInfo` (one owner, D-06).
        invoke.insert(
            "refreshWineVersionInfo",
            wine_dispatch::refresh_wine_version_info,
        );
        // Phase 87 (87-24, D-14): the renderer's wine validity check, the same slice. The sidecar no
        // longer registers `wine.isValidVersion` (one owner, D-06).
        invoke.insert("wine.isValidVersion", wine_dispatch::wine_is_valid_version);
        // Phase 87 (87-26, D-14): the renderer's wine list, the same slice, over the crate's discovery.
        // The sidecar no longer registers `getAlternativeWine` (one owner, D-06).
        invoke.insert("getAlternativeWine", wine_dispatch::get_alternative_wine);
        // Phase 87 (87-35, D-14): the renderer's Winetricks queue state and cancel, the same slice, over the
        // crate's apply queue. The sidecar no longer registers either (one owner, D-06): the renderer reads
        // the one queue that `winetricksApply` feeds.
        // 98.1-12: the DXVK toggles and the Winetricks channels, whose game facts are gathered in Rust.
        invoke.insert("toggleDXVK", wine_dispatch::toggle_dxvk);
        invoke.insert("toggleDXVKNVAPI", wine_dispatch::toggle_dxvk_nvapi);
        invoke.insert("runWineCommand", wine_dispatch::run_wine_command);
        invoke.insert(
            "runWineCommandForGame",
            wine_dispatch::run_wine_command_for_game,
        );
        invoke.insert("callTool", wine_dispatch::call_tool);
        invoke.insert("toggleVKD3D", wine_dispatch::toggle_vkd3d);
        invoke.insert("winetricksApply", wine_dispatch::winetricks_apply);
        invoke.insert("winetricksAvailable", wine_dispatch::winetricks_available);
        invoke.insert("winetricksInstalled", wine_dispatch::winetricks_installed);
        invoke.insert(
            "winetricksQueueState",
            wine_dispatch::winetricks_queue_state,
        );
        invoke.insert(
            "winetricksCancelRemaining",
            wine_dispatch::winetricks_cancel_remaining,
        );
        // Phase 87 (87-20, D-14): the renderer's wine-version install and removal. The sidecar no
        // longer registers either (one owner, D-06); an install's cancel is the renderer's
        // `abort(version)`, which `sidecar_send` offers to `wine_dispatch` first.
        invoke.insert("installWineVersion", wine_dispatch::install_wine_version);
        invoke.insert("removeWineVersion", wine_dispatch::remove_wine_version);
        // Phase 87 (87-28, D-14): the per-game bottle name the install dialogs show, run by the `engine`
        // slice over the crate's `engine_per_game_bottle_name`. The sidecar no longer registers
        // `getPerGameBottleName` (one owner, D-06).
        invoke.insert(
            "getPerGameBottleName",
            engine_dispatch::get_per_game_bottle_name,
        );
        // Phase 87 (87-28, D-14): the engine picker's rows and the global default engine, the same slice,
        // over `engine_list_options` and `engine_default_engine`. The default engine's Wine is the shell's
        // `EngineCtx.default_wine` (the Rust PATH rule, D-25 (b)). The sidecar no longer registers either
        // (one owner, D-06).
        invoke.insert("listEngineOptions", engine_dispatch::list_engine_options);
        invoke.insert("getDefaultEngine", engine_dispatch::get_default_engine);
        // 98.1-13: the engine state the game page and the badge read, its request built in Rust.
        invoke.insert("getEngineState", engine_dispatch::get_engine_state);
        // Phase 87 (87-49, D-14): recording that the user dismissed an engine notice, the same slice, over
        // `engine_notice_dismiss`. The notices store is read and written only through the StoreHost, and a
        // corrupt file is kept (FND-06). The sidecar no longer registers it (one owner, D-06).
        invoke.insert(
            "dismissEngineNotice",
            engine_dispatch::dismiss_engine_notice,
        );
        // Phase 88 (88-08, D-19): the renderer's known-fix lookup, run by the `knownfix` slice over the
        // crate's `knownfix_read` (local > bundled > remote, allow-listed). The sidecar no longer
        // registers `getKnownFixes` (one owner).
        invoke.insert("getKnownFixes", knownfix_dispatch::get_known_fixes);
        // Phase 88.1 (88.1-10, D-19, D-24): the Settings screen's system information, run by the `info` slice
        // over `gamelib-info`'s `sysinfo` (the probes, the pci.ids names, the runners' versions and the
        // single-flight cache). The sidecar no longer registers `getSystemInfo` (one owner).
        invoke.insert("getSystemInfo", info_dispatch::get_system_info);
        // Phase 88 (88-08, D-19): the game page's GameLib row, the same slice, over `knownfix_status`
        // (local and bundled layers only). The sidecar no longer registers `getGamelibFixStatus`.
        invoke.insert(
            "getGamelibFixStatus",
            knownfix_dispatch::get_gamelib_fix_status,
        );
        // Phase 94 (94-13, D-16): the Humble Spares view's gifted-at map and the ownership-override map, run by
        // the `humble` slice over the crate's store reads. The sidecar no longer registers either (one owner,
        // D-06).
        invoke.insert("humbleGetGiftedAt", humble_dispatch::get_gifted_at);
        invoke.insert(
            "humbleGetOwnershipOverrides",
            humble_dispatch::get_ownership_overrides,
        );
        // Phase 94 (94-29, D-16, D-24): every other Humble renderer channel, run by the same slice over the
        // crate's ops: the library sync and reads, the key state, the overrides, the sign-in and the reveal.
        // The sidecar no longer registers any of them (one owner, D-06).
        invoke.insert("humbleGetUserInfo", humble_dispatch::get_user_info);
        invoke.insert("humbleCheckHealth", humble_dispatch::check_health);
        invoke.insert("humbleSync", humble_dispatch::sync);
        invoke.insert("humbleGetKeys", humble_dispatch::get_keys);
        invoke.insert("humbleGetSyncState", humble_dispatch::get_sync_state);
        invoke.insert("humbleMarkRedeemed", humble_dispatch::mark_redeemed);
        invoke.insert("humbleUndoRedeemed", humble_dispatch::undo_redeemed);
        invoke.insert(
            "humbleGetRevealedKeyValue",
            humble_dispatch::get_revealed_key_value,
        );
        invoke.insert(
            "humbleGetClaimAnnotations",
            humble_dispatch::get_claim_annotations,
        );
        invoke.insert(
            "humbleSetOwnershipOverride",
            humble_dispatch::set_ownership_override,
        );
        invoke.insert(
            "humbleClearOwnershipOverride",
            humble_dispatch::clear_ownership_override,
        );
        invoke.insert(
            "humbleRecordGiftLinkOpened",
            humble_dispatch::record_gift_link_opened,
        );
        invoke.insert("humbleStartLogin", humble_dispatch::start_login);
        invoke.insert("humbleReconnect", humble_dispatch::reconnect);
        invoke.insert("humbleRevealKey", humble_dispatch::reveal_key);
        // Phase 91.1 (91.1-20, D-22): Epic's signed-in check, run by the `legendary` slice over the installed
        // `LegendaryCtx` (`user.json` exists). The sidecar no longer registers `isLoggedIn` (one owner, D-12).
        invoke.insert("isLoggedIn", legendary_native::is_logged_in);
        // Phase 91.1 (91.1-20, D-22): the signed-in Epic account and the Epic service status, the same slice. The
        // account is `LegendaryUser.getUserInfo` (it keeps the stored `userInfo` in step with `user.json`); the
        // status is `isEpicServiceOffline` through the crate's status seam (only `major_outage` counts, D-27). The
        // sidecar no longer registers either (one owner, D-12).
        invoke.insert("getUserInfo", legendary_native::get_user_info);
        invoke.insert(
            "getEpicGamesStatus",
            legendary_native::get_epic_games_status,
        );
        // Phase 91.1 (91.1-21, D-22): the Legendary game-overrides document the install dialog reads, the same slice, over the
        // crate's `legendary_game_override` (the seven-day cache, else `heroic.legendary.gl`). The sidecar no longer registers it.
        invoke.insert("getGameOverride", legendary_native::get_game_override);
        // Phase 91.1 (91.1-21, D-22): a title's selective-download list (the crate's `legendary_game_sdl`) and the Epic Games Launcher
        // sync toggle (`legendary egl-sync` through the crate's runner, a `Helper` spawn, never `block_on`), the same slice. The sidecar
        // no longer registers either (one owner, D-12).
        invoke.insert("getGameSdl", legendary_native::get_game_sdl);
        invoke.insert("egsSync", legendary_native::egs_sync);
        // Phase 91.1 (91.1-22, D-22): the EOS overlay's install record (the crate's `legendary_eos_status`), the same slice. The sidecar
        // no longer registers it (one owner, D-12); the other seven EOS channels follow in this plan.
        invoke.insert("getEosOverlayStatus", legendary_native::eos_status);
        // Phase 91.1 (91.1-22, D-22): the other seven EOS overlay channels, the same slice, over the crate's `legendary_eos_*` ops. The runs
        // (`eos-overlay install`, `enable`, `disable`, `info`, `remove` and legendary's `status`) are the crate's runner under the `Helper`
        // spawn class on the async runtime, never `block_on`. The slice has no worker, so like the TS these invokes are not ordered: an
        // install is user-initiated one at a time and an enable or disable is one game's own toggle. The sidecar registers none of them.
        invoke.insert(
            "getLatestEosOverlayVersion",
            legendary_native::eos_latest_version,
        );
        invoke.insert("updateEosOverlayInfo", legendary_native::eos_update_info);
        invoke.insert("installEosOverlay", legendary_native::eos_install);
        invoke.insert("removeEosOverlay", legendary_native::eos_remove);
        invoke.insert("enableEosOverlay", legendary_native::eos_enable);
        invoke.insert("disableEosOverlay", legendary_native::eos_disable);
        invoke.insert("isEosOverlayEnabled", legendary_native::eos_is_enabled);
        // Phase 91.2 (91.2-06, gap 3): the renderer's library and user read, the same slice. `readConfig('library')` runs the crate's
        // `legendary_refresh` (D-51 bounded) and answers `legendary_games_list`; `readConfig('user')` answers the signed-in account's
        // display name or an empty text. The sidecar no longer registers it (one owner, D-12), so nothing there reaches `legendary/user`.
        invoke.insert("readConfig", legendary_native::read_config);
        // Phase 92.1 (92.1-04, D-21): `gogdl --version`, run by the `gog` slice over the installed `GogCtx` (the crate's `gog_version`, the runner
        // host appended by the shell). The sidecar no longer registers it (one owner, D-12).
        invoke.insert("getGogdlVersion", gog_native::get_gogdl_version);
        // Phase 92.1 (92.1-04, D-21): the Linux installers' languages and the private-branch password pair, the same slice, over the crate's
        // `gog_linux_installer_languages`, `gog_branch_password_get` and `gog_branch_password_set`. The sidecar registers none of them.
        invoke.insert(
            "getGOGLinuxInstallersLangs",
            gog_native::get_gog_linux_installers_langs,
        );
        invoke.insert(
            "getPrivateBranchPassword",
            gog_native::get_private_branch_password,
        );
        invoke.insert(
            "setPrivateBranchPassword",
            gog_native::set_private_branch_password,
        );
        // Phase 92.1 (92.1-04, D-21): the GOG discounts, the same slice. The Rust GOG credentials give the access token (read only when a
        // filter flag asks for the account), which goes in memory to the info crate's `info_gog_discounts`. The sidecar no longer registers it.
        invoke.insert("getGogDiscounts", gog_native::get_gog_discounts);
        // Phase 92.1 (92.1-09, D-21): the cloud-save sync, the same slice, over the crate's `gog_sync_saves` (the runner host appended by the
        // shell). The direction word is checked against the crate's closed set before anything runs. The sidecar no longer registers it.
        invoke.insert("syncGOGSaves", gog_native::sync_gog_saves);
        // Phase 92.1 (92.1-09, D-21): the two Cyberpunk REDmod channels, the same slice, over the crate's `gog_cyberpunk_mods` and
        // `gog_set_cyberpunk_mod_config` (no runner host) and the Rust GOG library the boot task loads. The sidecar registers neither.
        invoke.insert(
            "getAvailableCyberpunkMods",
            gog_native::get_available_cyberpunk_mods,
        );
        invoke.insert(
            "setCyberpunkModConfig",
            gog_native::set_cyberpunk_mod_config,
        );
        // Phase 92.1 (92.1-13, D-21): the GOG sign-in, the same slice, over the crate's `gog_login` (the authorization code handed over as it
        // is, the runner host appended by the shell). The code never reaches a log line or an answer. The sidecar no longer registers it.
        invoke.insert("authGOG", gog_native::auth_gog);
        // Phase 92.3 (92.3-15, D-21): the Amazon sign-in window's data, the `nile` slice over the crate's `nile_login_data` (the runner host
        // appended by the shell). A stored session that is in the way is removed by the crate and asked again, so the window opens. The
        // sidecar no longer registers it (one owner).
        invoke.insert("getAmazonLoginData", nile_native::get_amazon_login_data);
        // The rest of Amazon's sign-in, the same slice: the register data the window captured goes to the crate's `nile_login` (a refusal is
        // `{ status: "failed" }`; no value is logged or echoed), the sign-out is `nile_logout` (its cookie wipe over the shell's login window),
        // the stored account is `nile_user_data` and the version is `nile --version`. The sidecar no longer registers any of them.
        invoke.insert("authAmazon", nile_native::auth_amazon);
        invoke.insert("logoutAmazon", nile_native::logout_amazon);
        invoke.insert("getAmazonUserInfo", nile_native::get_amazon_user_info);
        invoke.insert("getNileVersion", nile_native::get_nile_version);
        // Decision E (92.3-15): Epic's last two sidecar auth channels, the `legendary` slice over the crate's `legendary_login` and
        // `legendary_logout`. The sign-in and the sign-out are noted to the sign-in owner in process. The sidecar no longer registers them.
        invoke.insert("login", legendary_native::login);
        invoke.insert("logoutLegendary", legendary_native::logout_legendary);
        // Phase 90 (90-15, SC1, D-06): the QR sign-in the renderer's login window drives, run by the `steamsvc`
        // slice over the installed services. The sidecar no longer registers either (one owner, D-06).
        invoke.insert("steamStartQR", steamsvc_dispatch::steam_start_qr);
        invoke.insert("steamPollQR", steamsvc_dispatch::steam_poll_qr);
        // The credential and SteamGuard sign-in, the identity and synced-at reads, the key redeem and the guided
        // client install, run by the same slice. The sidecar no longer registers any of them (one owner, D-06).
        invoke.insert(
            "steamPollCredential",
            steamsvc_dispatch::steam_poll_credential,
        );
        invoke.insert(
            "steamStartCredentials",
            steamsvc_dispatch::steam_start_credentials,
        );
        invoke.insert("steamSubmitGuard", steamsvc_dispatch::steam_submit_guard);
        invoke.insert("getSteamUserInfo", steamsvc_dispatch::get_steam_user_info);
        invoke.insert(
            "checkSteamInstalled",
            steamsvc_dispatch::check_steam_installed,
        );
        invoke.insert("getSteamSyncedAt", steamsvc_dispatch::get_steam_synced_at);
        invoke.insert("redeemSteamKey", steamsvc_dispatch::redeem_steam_key);
        invoke.insert(
            "steamClientSetupStart",
            steamsvc_dispatch::steam_client_setup_start,
        );
        invoke.insert(
            "steamClientSetupRecheck",
            steamsvc_dispatch::steam_client_setup_recheck,
        );
        // Phase 90.1 (90.1-20, D-06, D-15): the game page's Steam update row and the update confirm, run by the
        // `steaminstall` slice over the installed install context. The sidecar no longer registers it (one owner,
        // no fallback), and the reply is byte-equal to the TypeScript's, so the renderer is unchanged.
        invoke.insert(
            "getSteamUpdateInfo",
            steaminstall_dispatch::get_steam_update_info,
        );
        // The install dialog's and the Install tab's opt-in DLC, the same slice. It never logs on.
        invoke.insert(
            "getSteamOptInDlc",
            steaminstall_dispatch::get_steam_opt_in_dlc,
        );
        // Phase 90.2 (90.2-22, D-06): the game page's pending-adoption note, run by the `steamlaunch` slice over the
        // installed launch path's one `AdoptionHost`. The sidecar no longer registers it (one owner, no fallback), and
        // the reply is byte-equal to the TypeScript's.
        invoke.insert(
            "steamAdoptionStatus",
            steamlaunch_dispatch::steam_adoption_status,
        );
        // The note's two actions (D-02, D-03) and the install form's bottle-eligibility and bridge-route verdicts, the
        // same slice. The crate decides each (a restart refused while a bridged game runs); its spawns are Helper
        // class with fixed argv. The bridge write `setSteamBridgeUserRoute` stays on the sidecar.
        invoke.insert(
            "steamAdoptionRestartNow",
            steamlaunch_dispatch::steam_adoption_restart_now,
        );
        invoke.insert(
            "steamAdoptionOpenSteam",
            steamlaunch_dispatch::steam_adoption_open_steam,
        );
        invoke.insert(
            "isSteamBottleEligible",
            steamlaunch_dispatch::is_steam_bottle_eligible,
        );
        invoke.insert(
            "getSteamBridgeRoute",
            steamlaunch_dispatch::get_steam_bridge_route,
        );
        // Phase 98.2 (98.2-04): the game page's Steam actions, the same slice over `gamelib_app::steam_actions`. The
        // appId guard runs before any crate call and every failure answers closed; the sidecar registers none of them.
        invoke.insert(
            "steamDirectLaunchVerdict",
            steamlaunch_dispatch::steam_direct_launch_verdict,
        );
        invoke.insert(
            "steamLaunchWithoutSteamOnce",
            steamlaunch_dispatch::steam_launch_without_steam_once,
        );
        invoke.insert("steamPlayHere", steamlaunch_dispatch::steam_play_here);
        // Phase 98.2 (98.2-06): the renderer's Play, answered when the launch is over. It runs on its own `launch` thread,
        // behind the settings barrier and the input bounds; the sidecar no longer registers it.
        invoke.insert("launch", launch_native::launch);
        // Phase 96.3 (96.3-09, STM-04): the bottled-Steam setup's three renderer channels, run over the bottled context. The
        // setup runs as a task of the session runtime; the sidecar no longer registers any of them (one owner, no
        // fallback), and `isSteamBottleProvisioned` has no renderer caller and no channel.
        invoke.insert(
            "steamBottleProvision",
            steamlaunch_dispatch::steam_bottle_provision,
        );
        invoke.insert(
            "steamBottleStatus",
            steamlaunch_dispatch::steam_bottle_status,
        );
        invoke.insert(
            "persistBottleWineVersion",
            steamlaunch_dispatch::persist_bottle_wine_version,
        );
        // The install form's Steam targets (the native-install and experimental InstallApp settings, the Rust
        // eligibility verdict and `steaminstall`'s registered libraries) and the delete route (the install root and the
        // pending adoption record), the same slice. Each keeps the TS's closed reply for a non-numeric appName and for
        // every failure.
        invoke.insert(
            "listSteamLibraryTargets",
            steamlaunch_dispatch::list_steam_library_targets,
        );
        invoke.insert(
            "getSteamInstallAppTargets",
            steamlaunch_dispatch::get_steam_install_app_targets,
        );
        invoke.insert(
            "getSteamDeleteRoute",
            steamlaunch_dispatch::get_steam_delete_route,
        );
        // Phase 98.3 (98.3-03): the three small Steam bridge channels, `steam_bridge_native`: the pre-install size, the
        // bridge or bottle override and the remove-all-copies sweep (it deletes files). The sidecar no longer registers
        // any of them (one owner).
        invoke.insert(
            "getSteamInstallSize",
            steam_bridge_native::get_steam_install_size,
        );
        invoke.insert(
            "setSteamBridgeUserRoute",
            steam_bridge_native::set_steam_bridge_user_route,
        );
        invoke.insert(
            "steamRemoveAllCopies",
            steam_bridge_native::steam_remove_all_copies,
        );
        invoke.insert("getLogContent", log_dispatch::get_log_content);
        invoke.insert("uploadLogFile", log_upload::upload_log_file);
        invoke.insert("getUploadedLogFiles", log_upload::get_uploaded_log_files);
        invoke.insert(
            "deleteUploadedLogFile",
            log_upload::delete_uploaded_log_file,
        );
        // Phase 85 (85-16): the renderer's lazy store fetch, answered from StoreHost (slice `store`).
        invoke.insert(store_native::STORE_FETCH_CHANNEL, store_native::store_fetch);
        // Phase 85 (85-17): the renderer's store writes, applied by Rust through StoreHost. The
        // confirmed write is an invoke on a blocking thread; the sends run on the store slice worker.
        invoke.insert(
            store_native::STORE_SET_CHECKED_CHANNEL,
            store_native::store_set_checked,
        );
        send.insert(
            store_native::STORE_SET_CHANNEL,
            SendRoute {
                slice: STORE_SLICE,
                validate: |args| store_native::parse_store_set(args).map(SendPayload::StoreWrite),
            },
        );
        send.insert(
            store_native::STORE_DELETE_CHANNEL,
            SendRoute {
                slice: STORE_SLICE,
                validate: |args| {
                    store_native::parse_store_delete(args).map(SendPayload::StoreWrite)
                },
            },
        );
        send.insert(
            store_native::STORE_NEW_CHANNEL,
            SendRoute {
                slice: STORE_SLICE,
                validate: |args| store_native::parse_store_new(args).map(SendPayload::StoreNew),
            },
        );
        // Phase 88.1 (88.1-10, D-19): Settings' "copy system information", a send of the `info` slice: it takes
        // no argument and is queued behind an earlier copy; the worker reads the cached information, formats
        // it and writes the clipboard. The sidecar no longer registers it (one owner).
        send.insert(
            "copySystemInfoToClipboard",
            SendRoute {
                slice: INFO_SLICE,
                validate: |args| {
                    if args.is_empty() {
                        Ok(SendPayload::CopySystemInfo)
                    } else {
                        Err("too_big")
                    }
                },
            },
        );
        // Phase 90 (90-15, G-30-01): "Sign out" is a send of the `steamsvc` slice (the renderer fires it and awaits
        // nothing), never an invoke: it takes no argument and is queued behind an earlier sign-out; the worker
        // starts the services' sign-out on the async runtime. The sidecar no longer registers it (one owner).
        send.insert(
            "logoutSteam",
            SendRoute {
                slice: STEAMSVC_SLICE,
                validate: |args| {
                    if args.is_empty() {
                        Ok(SendPayload::SteamLogout)
                    } else {
                        Err("too_big")
                    }
                },
            },
        );
        // Phase 92.1 (92.1-13, D-21, G-30-01): GOG's "Sign out" is a send of the `gog` slice (the renderer fires it and awaits nothing), never
        // an invoke: it takes no argument and is queued on the slice's one FIFO worker, which runs the crate's `gog_logout` to the end, so a
        // second sign-out waits for the first. The sidecar no longer registers it (one owner).
        send.insert(
            "logoutGOG",
            SendRoute {
                slice: GOG_SLICE,
                validate: |args| {
                    if args.is_empty() {
                        Ok(SendPayload::GogLogout)
                    } else {
                        Err("too_big")
                    }
                },
            },
        );
        send.insert(
            "clearAchievementCache",
            SendRoute {
                slice: GOG_SLICE,
                validate: gog_native::parse_clear_achievement_cache,
            },
        );
        // Phase 98.2 (98.2-23): Clear Cache, `clear_cache_native` over `gamelib_app::clear_cache`. It empties store caches only;
        // the sidecar no longer registers it (one owner).
        send.insert(
            "clearCache",
            SendRoute {
                slice: APP_SHELL_SLICE,
                validate: clear_cache_native::parse_clear_cache,
            },
        );
        send.insert(
            "abort",
            SendRoute {
                slice: APP_SHELL_SLICE,
                validate: app_shell_native::parse_abort,
            },
        );
        // Phase 94 (94-29, D-16): the Humble sign-out and the silent sign-in cancel are sends of the `humble` slice
        // (G-30-01: the renderer fires them and awaits nothing, so an invoke would fail silently). They take no
        // argument and queue on the slice's one FIFO worker. A disconnect runs the crate's synchronous entry point
        // and holds the worker through the webview wipe, so a stop-login behind it waits and then runs, in the
        // order the renderer sent them. The sidecar no longer registers either (one owner).
        send.insert(
            "humbleDisconnect",
            SendRoute {
                slice: HUMBLE_SLICE,
                validate: |args| {
                    if args.is_empty() {
                        Ok(SendPayload::HumbleDisconnect)
                    } else {
                        Err("too_big")
                    }
                },
            },
        );
        send.insert(
            "humbleStopLogin",
            SendRoute {
                slice: HUMBLE_SLICE,
                validate: |args| {
                    if args.is_empty() {
                        Ok(SendPayload::HumbleStopLogin)
                    } else {
                        Err("too_big")
                    }
                },
            },
        );
        // Phase 92.3 (92.3-11, G-30-01): "Add a game" in the sideload dialog is a send of the `sideload` slice (the renderer fires it and
        // awaits nothing, so an invoke would fail silently). Its one argument is the strict sideload game info; an invalid one is dropped
        // and logged by name. The slice's one FIFO worker runs the crate's `sideload_add_new_app` to the end. The sidecar no longer
        // registers it (one owner).
        send.insert(
            "addNewApp",
            SendRoute {
                slice: SIDELOAD_SLICE,
                validate: sideload_dispatch::parse_add_new_app,
            },
        );
        // Phase 93 (93-17, D-10): the download queue is the Rust actor's. `install` and `updateGame` answer once their element is
        // queued; the four controls are sends of the `downloads` slice (G-30-01). The sidecar registers none of the seven.
        invoke.insert("install", downloads_dispatch::install_game);
        invoke.insert("updateGame", downloads_dispatch::update_game);
        invoke.insert(
            "getDMQueueInformation",
            downloads_dispatch::get_dm_queue_information,
        );
        for (channel, validate) in [
            (
                "removeFromDMQueue",
                downloads_dispatch::parse_remove as SendValidator,
            ),
            ("pauseCurrentDownload", downloads_dispatch::parse_pause),
            ("resumeCurrentDownload", downloads_dispatch::parse_resume),
            ("cancelDownload", downloads_dispatch::parse_cancel),
        ] {
            send.insert(
                channel,
                SendRoute {
                    slice: DOWNLOADS_SLICE,
                    validate,
                },
            );
        }
        // Phase 98.1 (98.1-15): the renderer's shortcut channels, their input built in Rust. The sidecar no longer
        // registers them (one owner).
        invoke.insert("shortcutsExists", shortcuts_native::shortcuts_exists);
        invoke.insert("addShortcut", shortcuts_native::add_shortcut);
        invoke.insert("removeShortcut", shortcuts_native::remove_shortcut);
        invoke.insert("addToSteam", shortcuts_native::add_to_steam);
        invoke.insert("removeFromSteam", shortcuts_native::remove_from_steam);
        invoke.insert("isAddedToSteam", shortcuts_native::is_added_to_steam);
        // Phase 98.1 (98.1-07): the settings write and the reads behind it, on the durable `settings` slice. The sidecar no
        // longer registers either (one owner).
        invoke.insert("requestAppSettings", settings_native::request_app_settings);
        invoke.insert(
            "requestGameSettings",
            settings_native::request_game_settings,
        );
        invoke.insert("getGameSettings", settings_native::get_game_settings);
        // Phase 98.1 (98.1-17): the install dialogs' save, answered once it is written.
        invoke.insert("writeConfig", settings_native::write_config);
        // The Settings screen's two host questions (98.1-17); neither reads a setting.
        invoke.insert("showUpdateSetting", settings_native::show_update_setting);
        invoke.insert("hasExecutable", settings_native::has_executable);
        send.insert(
            "setSetting",
            SendRoute {
                slice: SETTINGS_SLICE,
                validate: settings_native::parse_set_setting,
            },
        );
        // Phase 98.1 (98.1-09): the tray colour, a send of the same slice so it follows the setting it applies.
        send.insert(
            "changeTrayColor",
            SendRoute {
                slice: SETTINGS_SLICE,
                validate: settings_native::parse_change_tray_color,
            },
        );
        // The language change (98.1-09), ordered with the settings reads behind it.
        send.insert(
            "changeLanguage",
            SendRoute {
                slice: SETTINGS_SLICE,
                validate: settings_native::parse_change_language,
            },
        );
        let mut queues: HashMap<&'static str, SliceQueue> = HashMap::new();
        for slice in [
            SETTINGS_SLICE,
            DOWNLOADS_SLICE,
            APP_SHELL_SLICE,
            LOGGER_SLICE,
            STORE_SLICE,
            INFO_SLICE,
            STEAMSVC_SLICE,
            HUMBLE_SLICE,
            GOG_SLICE,
            SIDELOAD_SLICE,
        ] {
            let worker_ctx = Arc::clone(&ctx);
            queues.insert(
                slice,
                spawn_slice_worker_with(
                    slice,
                    shutdown.clone(),
                    [STORE_SLICE, DOWNLOADS_SLICE, SETTINGS_SLICE].contains(&slice),
                    move |job| run_send_job(&worker_ctx, job),
                ),
            );
        }
        if let Some(queue) = queues.get(STORE_SLICE) {
            let _ = ctx.store_queue.set(queue.clone());
        }
        if let Some(queue) = queues.get(SETTINGS_SLICE) {
            let _ = ctx.settings_queue.set(queue.clone());
        }
        Self {
            ctx,
            invoke,
            send,
            queues,
        }
    }

    /// The shared context the invoke handlers receive.
    pub(crate) fn ctx(&self) -> Arc<NativeCtx> {
        Arc::clone(&self.ctx)
    }

    /// Serve a native-owned send, or `None` when the sidecar owns `channel` (D-04: there is no
    /// fallback to the sidecar on any outcome).
    ///
    /// Runs on the caller's thread, which is the main thread: it only validates (pure, bounded)
    /// and enqueues. Invalid args are dropped and logged by channel name only (T-34.6-16-02), and
    /// answer `Ok(())` exactly as the sidecar dropped a bad send before (D-03 as refined by
    /// research F3). `Err` is only a worker that is gone.
    pub(crate) fn route_send(&self, channel: &str, args: &[Value]) -> Option<Result<(), String>> {
        let (name, route) = self.send.get_key_value(channel)?;
        let payload = match (route.validate)(args) {
            Ok(payload) => payload,
            Err(_category) => {
                shell_eprintln!("{}", rejection_line(channel));
                return Some(Ok(()));
            }
        };
        let Some(queue) = self.queues.get(route.slice) else {
            return Some(Err(format!(
                "no native send queue for {}",
                echo_channel(channel)
            )));
        };
        Some(queue.enqueue(NativeSendJob {
            channel: name,
            payload,
        }))
    }

    /// The validator of a native send channel, for the manifest-vector test.
    #[allow(dead_code)] // consumed by the manifest-vector tests
    pub(crate) fn send_validator(&self, channel: &str) -> Option<SendValidator> {
        self.send.get(channel).map(|route| route.validate)
    }

    /// The handler for a native-owned invoke channel; `None` means the sidecar owns it.
    pub(crate) fn invoke_handler(&self, channel: &str) -> Option<InvokeHandler> {
        self.invoke.get(channel).copied()
    }

    /// Sorted invoke channel names, for the ownership test.
    #[allow(dead_code)] // consumed by the ownership tests
    pub(crate) fn invoke_channels(&self) -> Vec<&'static str> {
        let mut names: Vec<&'static str> = self.invoke.keys().copied().collect();
        names.sort_unstable();
        names
    }

    /// Sorted send channel names, for the ownership test.
    #[allow(dead_code)] // consumed by the ownership tests
    pub(crate) fn send_channels(&self) -> Vec<&'static str> {
        let mut names: Vec<&'static str> = self.send.keys().copied().collect();
        names.sort_unstable();
        names
    }
}

const PATH_SEGMENT_MAX: usize = 64;

/// Equal to the TS `sanitisePath` (`src/backend/sidecar/ipcValidation.ts`): `(args)` is kept
/// verbatim, every `.`-separated segment is cut to 64 characters and anything outside
/// `[A-Za-z0-9_-]` becomes `?`, so a path can neither flood nor forge a log line.
fn sanitise_path(path: &str) -> String {
    if path == "(args)" {
        return path.to_string();
    }
    path.split('.')
        .map(|seg| {
            seg.chars()
                .take(PATH_SEGMENT_MAX)
                .map(|c| {
                    if c.is_ascii_alphanumeric() || c == '_' || c == '-' {
                        c
                    } else {
                        '?'
                    }
                })
                .collect::<String>()
        })
        .collect::<Vec<_>>()
        .join(".")
}

/// The wire error for a native invoke whose args failed validation: the same
/// `IPC_INVALID_ARGS_MARKER` plus JSON tail the sidecar's `formatIpcInvalidArgsError` emits, with
/// the channel cut by `echo_channel`, sanitised paths and zod-vocabulary codes. It never carries
/// an argument value (D-10, T-83-08).
pub(crate) fn invalid_args(channel: &str, paths: &[&str], codes: &[&str]) -> String {
    let paths: Vec<String> = paths.iter().map(|p| sanitise_path(p)).collect();
    let codes: Vec<String> = codes.iter().map(|c| sanitise_path(c)).collect();
    let payload = json!({
        "code": IPC_INVALID_ARGS,
        "channel": echo_channel(channel),
        "paths": paths,
        "codes": codes,
    });
    format!("{IPC_INVALID_ARGS_MARKER} {payload}")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ipc_contract::{NATIVE_INVOKE_CHANNELS, NATIVE_SEND_CHANNELS};
    use crate::relay_commands::relay_channel_verdict;
    use std::sync::mpsc::Receiver;
    use std::time::Duration;

    const MANIFEST: &str = include_str!("../../src/common/types/ipc/nativeChannels.json");

    /// The thread `run_native` now uses carries no tokio runtime context, so the production
    /// `ProcSpawner` (which refuses inside one) runs an Output spawn and answers its exit code.
    #[cfg(unix)]
    #[test]
    fn on_plain_thread_runs_the_production_spawner_with_no_runtime_context() {
        use gamelib_steamlaunch::ports::{ProcSpawn, SpawnRequest};
        let out = tauri::async_runtime::block_on(on_plain_thread("test-plain", || {
            let spawner = gamelib_steamlaunch::prod::ProcSpawner::new(Shutdown::new());
            let answer = spawner.spawn(SpawnRequest::helper_output(
                "test-probe",
                vec!["/bin/sh".into(), "-c".into(), "exit 0".into()],
                Duration::from_secs(2),
            ));
            answer.code
        }))
        .expect("the thread answers");
        // `ProcSpawner` refuses every Output spawn inside a tokio runtime context (`code` is `None`), so
        // `Some(0)` is the proof that this thread carries none.
        assert_eq!(out, Some(0));
    }

    #[cfg(unix)]
    #[test]
    fn on_plain_thread_answers_a_panic_as_an_error() {
        let out = tauri::async_runtime::block_on(on_plain_thread("test-panic", || -> u8 {
            panic!("boom")
        }));
        assert_eq!(out, Err("test-panic: panic".to_string()));
    }

    /// A recording host: every `open_url` reports the URL and the name of the thread it ran on.
    struct RecordingHost {
        tx: Sender<(String, Option<String>)>,
    }

    impl NativeHost for RecordingHost {
        fn open_url(&self, url: String) {
            let _ = self
                .tx
                .send((url, thread::current().name().map(str::to_string)));
        }

        fn reveal_path(&self, _path: String) {}
    }

    /// A router over a recording host and its own `Shutdown` (never the global one).
    fn recording_router() -> (NativeRouter, Receiver<(String, Option<String>)>) {
        let (tx, rx) = mpsc_channel();
        let router = NativeRouter::with_shutdown(ctx_of(RecordingHost { tx }), Shutdown::new());
        (router, rx)
    }

    fn router() -> NativeRouter {
        recording_router().0
    }

    /// A context over `host` with no log paths.
    fn ctx_of(host: impl NativeHost) -> Arc<NativeCtx> {
        Arc::new(NativeCtx::for_tests(Arc::new(host), None))
    }

    /// Drive a native invoke future to its result.
    fn run(handler: InvokeHandler, ctx: &Arc<NativeCtx>, args: &[Value]) -> Result<Value, String> {
        tauri::async_runtime::block_on(handler(Arc::clone(ctx), args.to_vec()))
    }

    /// The URL of a job built by [`job`].
    fn url_of(job: &NativeSendJob) -> String {
        match &job.payload {
            SendPayload::Url(url) => url.clone(),
            other => panic!("expected a URL payload, got {other:?}"),
        }
    }

    fn manifest() -> Value {
        serde_json::from_str(MANIFEST).expect("manifest parses")
    }

    fn vectors(spec: &Value, key: &str) -> Vec<Vec<Value>> {
        spec[key]
            .as_array()
            .unwrap_or_else(|| panic!("{key} is an array"))
            .iter()
            .map(|v| v.as_array().expect("vector is an array").clone())
            .collect()
    }

    fn tail(err: &str) -> Value {
        let rest = err
            .strip_prefix(IPC_INVALID_ARGS_MARKER)
            .unwrap_or_else(|| panic!("no INVALID_ARGS marker in {err}"));
        serde_json::from_str(rest.trim()).expect("tail is JSON")
    }

    /// 98.2-22 (SC2, T-98.2-61): the update check is a native invoke of the `app-shell` slice that takes no argument. In a
    /// test process nothing installed the check's context, so a well-formed call answers its fixed not-ready word.
    #[test]
    fn native_manifest_check_game_updates_takes_no_argument_and_reaches_the_rust_check() {
        let m = manifest();
        let spec = &m["channels"]["checkGameUpdates"];
        assert_eq!(spec["slice"], APP_SHELL_SLICE);
        assert_eq!(spec["kind"], "invoke");
        let router = router();
        let ctx = router.ctx();
        let handler = router
            .invoke_handler("checkGameUpdates")
            .expect("a native handler");
        let invalid = vectors(spec, "invalid");
        assert!(!invalid.is_empty());
        for args in invalid {
            let err = run(handler, &ctx, &args).expect_err("an argument is refused");
            assert_eq!(tail(&err)["channel"], "checkGameUpdates", "{err}");
        }
        assert_eq!(vectors(spec, "valid"), vec![Vec::<Value>::new()]);
        assert_eq!(
            run(handler, &ctx, &[]),
            Err("checkGameUpdates:not-ready".to_string())
        );
    }

    #[test]
    fn native_router_invoke_keys_equal_generated_native_invoke_set() {
        let router = router();
        assert_eq!(router.invoke_channels(), NATIVE_INVOKE_CHANNELS.to_vec());
    }

    #[test]
    fn native_router_send_keys_equal_generated_native_send_set() {
        let router = router();
        assert_eq!(router.send_channels(), NATIVE_SEND_CHANNELS.to_vec());
    }

    #[test]
    fn every_native_channel_is_on_the_renderer_allow_list() {
        for name in NATIVE_INVOKE_CHANNELS.iter().chain(NATIVE_SEND_CHANNELS) {
            assert!(
                relay_channel_verdict(name).is_ok(),
                "{name} not allow-listed"
            );
        }
    }

    #[test]
    fn the_router_does_not_claim_sidecar_channels() {
        let router = router();
        // The sidecar answers no renderer channel (98.4-10 took `oauthCaptureLogin`, the last; 98.4-09 took `getLatestReleases` and
        // `frontendReady`), so both halves are held by a name no manifest holds. (98-11: `getInstallInfo` was the invoke example until
        // it went native too, and `kill` until 98.3-10; 98.2-23: `clearCache` and, at 98.2-24, `resetHeroic` were the send one;
        // `quit` until 98.4-06.)
        assert!(router.invoke_handler("notAChannel").is_none());
        assert!(router.invoke_handler("oauthCaptureLogin").is_some());
        assert!(router.send_validator("notAChannel").is_none());
        assert!(router.route_send("notAChannel", &[]).is_none());
        assert!(router.invoke_handler("").is_none());
        assert!(router.invoke_handler("getHeroicVersion").is_some());
    }

    #[test]
    fn native_manifest_vectors_valid_accept_invalid_reject() {
        let router = router();
        let m = manifest();
        let channels = m["channels"].as_object().expect("channels object");
        for (name, spec) in channels {
            if spec["kind"] == "send" {
                let validate = router
                    .send_validator(name)
                    .unwrap_or_else(|| panic!("{name} has no native send validator"));
                for args in vectors(spec, "valid") {
                    assert!(validate(&args).is_ok(), "{name} rejected valid {args:?}");
                }
                for args in vectors(spec, "invalid") {
                    assert!(validate(&args).is_err(), "{name} accepted invalid {args:?}");
                }
                continue;
            }
            let handler = router
                .invoke_handler(name)
                .unwrap_or_else(|| panic!("{name} has no native handler"));
            let ctx = router.ctx();
            for args in vectors(spec, "valid") {
                // A valid vector is one the validator accepts. Whether the handler then succeeds
                // can depend on the file system or the network (an upload of a log that does not
                // exist rejects), so only the INVALID_ARGS marker counts as a rejection here.
                if let Err(e) = run(handler, &ctx, &args) {
                    assert!(
                        !e.starts_with(IPC_INVALID_ARGS_MARKER),
                        "{name} rejected valid {args:?}: {e}"
                    );
                }
            }
            for args in vectors(spec, "invalid") {
                let err = run(handler, &ctx, &args)
                    .err()
                    .unwrap_or_else(|| panic!("{name} accepted invalid {args:?}"));
                let payload = tail(&err);
                let mut keys: Vec<&str> = payload
                    .as_object()
                    .unwrap()
                    .keys()
                    .map(String::as_str)
                    .collect();
                keys.sort_unstable();
                assert_eq!(keys, ["channel", "code", "codes", "paths"], "{name}");
                assert_eq!(payload["code"], IPC_INVALID_ARGS);
                assert_eq!(payload["channel"], name.as_str());
            }
        }
    }

    #[test]
    fn native_manifest_every_channel_has_an_invalid_vector() {
        let m = manifest();
        let channels = m["channels"].as_object().expect("channels object");
        let router = router();
        if channels.is_empty() {
            assert!(
                router.invoke_channels().is_empty(),
                "the manifest names no channel but the router has a handler"
            );
        }
        for (name, spec) in channels {
            assert!(
                !vectors(spec, "invalid").is_empty(),
                "{name} has no invalid vector: a native channel needs a negative test"
            );
        }
    }

    #[test]
    fn native_manifest_info_channels_are_registered_in_the_info_slice() {
        let m = manifest();
        let channels = m["channels"].as_object().expect("channels object");
        let router = router();
        let info: Vec<&str> = channels
            .iter()
            .filter(|(_, spec)| spec["slice"] == INFO_SLICE)
            .map(|(name, _)| name.as_str())
            .collect();
        assert!(info.contains(&"removeRecent"), "{info:?}");
        assert!(info.contains(&"getAllGameOverrides"), "{info:?}");
        assert!(info.contains(&"getGameMetadataOverride"), "{info:?}");
        assert!(info.contains(&"getAnticheatInfo"), "{info:?}");
        for name in [
            "steamgriddb.getGrids",
            "steamgriddb.getHeroes",
            "steamgriddb.hasApiKey",
            "steamgriddb.searchGame",
            "steamgriddb.setApiKey",
            "searchStores",
            "getWikiGameInfo",
            "getStoreSearchDeals",
            "getItadSteamGids",
            "itad.getKeyStatus",
            "itad.setApiKey",
        ] {
            assert!(info.contains(&name), "{name}: {info:?}");
        }
        assert!(info.contains(&"getSystemInfo"), "{info:?}");
        assert!(info.contains(&"copySystemInfoToClipboard"), "{info:?}");
        for name in info {
            // The info slice is invoke-only but for one send, the system-information copy (88.1-10),
            // which is why it has a send queue.
            if name == "copySystemInfoToClipboard" {
                assert_eq!(m["channels"][name]["kind"], "send", "{name}");
                assert!(router.send_validator(name).is_some(), "{name}");
                continue;
            }
            assert_eq!(m["channels"][name]["kind"], "invoke", "{name}");
            assert!(
                router.invoke_handler(name).is_some(),
                "{name} has no handler"
            );
        }
        assert!(router.queues.contains_key(INFO_SLICE));
    }

    #[test]
    fn native_manifest_wine_channels_are_registered_in_the_wine_slice() {
        let m = manifest();
        let channels = m["channels"].as_object().expect("channels object");
        let router = router();
        let wine: Vec<&str> = channels
            .iter()
            .filter(|(_, spec)| spec["slice"] == WINE_SLICE)
            .map(|(name, _)| name.as_str())
            .collect();
        assert!(wine.contains(&"isRuntimeInstalled"), "{wine:?}");
        assert!(wine.contains(&"downloadRuntime"), "{wine:?}");
        assert!(wine.contains(&"refreshWineVersionInfo"), "{wine:?}");
        assert!(wine.contains(&"wine.isValidVersion"), "{wine:?}");
        assert!(wine.contains(&"getAlternativeWine"), "{wine:?}");
        assert!(wine.contains(&"winetricksQueueState"), "{wine:?}");
        assert!(wine.contains(&"winetricksCancelRemaining"), "{wine:?}");
        assert!(wine.contains(&"installWineVersion"), "{wine:?}");
        assert!(wine.contains(&"removeWineVersion"), "{wine:?}");
        for name in wine {
            // The wine slice is invoke-only: no send queue exists for it.
            assert_eq!(m["channels"][name]["kind"], "invoke", "{name}");
            assert!(
                router.invoke_handler(name).is_some(),
                "{name} has no handler"
            );
        }
        assert!(!router.queues.contains_key(WINE_SLICE));
    }

    #[test]
    fn native_manifest_engine_channels_are_registered_in_the_engine_slice() {
        let m = manifest();
        let channels = m["channels"].as_object().expect("channels object");
        let router = router();
        let engine: Vec<&str> = channels
            .iter()
            .filter(|(_, spec)| spec["slice"] == ENGINE_SLICE)
            .map(|(name, _)| name.as_str())
            .collect();
        assert!(engine.contains(&"getPerGameBottleName"), "{engine:?}");
        assert!(engine.contains(&"listEngineOptions"), "{engine:?}");
        assert!(engine.contains(&"getDefaultEngine"), "{engine:?}");
        assert!(engine.contains(&"dismissEngineNotice"), "{engine:?}");
        for name in engine {
            // The engine slice is invoke-only: no send queue exists for it.
            assert_eq!(m["channels"][name]["kind"], "invoke", "{name}");
            assert!(
                router.invoke_handler(name).is_some(),
                "{name} has no handler"
            );
        }
        assert!(!router.queues.contains_key(ENGINE_SLICE));
    }

    #[test]
    fn native_manifest_knownfix_channels_are_registered_in_the_knownfix_slice() {
        let m = manifest();
        let channels = m["channels"].as_object().expect("channels object");
        let router = router();
        let knownfix: Vec<&str> = channels
            .iter()
            .filter(|(_, spec)| spec["slice"] == KNOWNFIX_SLICE)
            .map(|(name, _)| name.as_str())
            .collect();
        assert!(knownfix.contains(&"getKnownFixes"), "{knownfix:?}");
        assert!(knownfix.contains(&"getGamelibFixStatus"), "{knownfix:?}");
        for name in knownfix {
            // The knownfix slice is invoke-only: no send queue exists for it.
            assert_eq!(m["channels"][name]["kind"], "invoke", "{name}");
            assert!(
                router.invoke_handler(name).is_some(),
                "{name} has no handler"
            );
        }
        assert!(!router.queues.contains_key(KNOWNFIX_SLICE));
    }

    #[test]
    fn native_manifest_humble_channels_are_registered_in_the_humble_slice() {
        let m = manifest();
        let channels = m["channels"].as_object().expect("channels object");
        let router = router();
        let humble: Vec<&str> = channels
            .iter()
            .filter(|(_, spec)| spec["slice"] == HUMBLE_SLICE)
            .map(|(name, _)| name.as_str())
            .collect();
        // 94-13's two reads, 94-29's fifteen invokes and the two sends.
        assert_eq!(humble.len(), 19, "{humble:?}");
        assert!(humble.contains(&"humbleGetGiftedAt"), "{humble:?}");
        assert!(
            humble.contains(&"humbleGetOwnershipOverrides"),
            "{humble:?}"
        );
        for channel in gamelib_humble::RENDERER_CHANNELS {
            assert!(humble.contains(&channel.channel), "{}", channel.channel);
        }
        for name in humble {
            // The Humble slice is invoke-only but for the two sends, which is why it has a send queue.
            if name == "humbleDisconnect" || name == "humbleStopLogin" {
                assert_eq!(m["channels"][name]["kind"], "send", "{name}");
                assert!(router.send_validator(name).is_some(), "{name}");
                // A send registered as an invoke fails silently (G-30-01): it must be absent from the invoke map.
                assert!(router.invoke_handler(name).is_none(), "{name}");
                continue;
            }
            assert_eq!(m["channels"][name]["kind"], "invoke", "{name}");
            assert!(
                router.invoke_handler(name).is_some(),
                "{name} has no handler"
            );
            assert!(router.send_validator(name).is_none(), "{name}");
        }
        assert!(router.queues.contains_key(HUMBLE_SLICE));
    }

    #[test]
    fn native_manifest_legendary_channels_are_registered_in_the_legendary_slice() {
        let m = manifest();
        let channels = m["channels"].as_object().expect("channels object");
        let router = router();
        let legendary: Vec<&str> = channels
            .iter()
            .filter(|(_, spec)| spec["slice"] == LEGENDARY_SLICE)
            .map(|(name, _)| name.as_str())
            .collect();
        // 91.1-20's three Epic sign-in state reads, 91.1-21's `getGameOverride`, `getGameSdl` and `egsSync`, 91.1-22's eight EOS overlay channels
        // and 91.2-06's `readConfig`.
        // 92.3-15 adds Epic's last two sidecar auth channels, `login` and `logoutLegendary`.
        assert_eq!(legendary.len(), 17, "{legendary:?}");
        for name in [
            "isLoggedIn",
            "getUserInfo",
            "getEpicGamesStatus",
            "getGameOverride",
            "getGameSdl",
            "egsSync",
            "getEosOverlayStatus",
            "getLatestEosOverlayVersion",
            "updateEosOverlayInfo",
            "installEosOverlay",
            "removeEosOverlay",
            "enableEosOverlay",
            "disableEosOverlay",
            "isEosOverlayEnabled",
            "readConfig",
            "login",
            "logoutLegendary",
        ] {
            assert!(legendary.contains(&name), "{legendary:?}");
        }
        let ctx = router.ctx();
        for name in legendary {
            // The legendary slice is invoke-only: a channel in it has an invoke handler, no send route, and the slice has no queue.
            assert_eq!(m["channels"][name]["kind"], "invoke", "{name}");
            let handler = router
                .invoke_handler(name)
                .unwrap_or_else(|| panic!("{name} has no handler"));
            assert!(router.send_validator(name).is_none(), "{name}");
            // Every `invalid` vector is rejected with the fixed invalid-args marker, whether or not the context is installed.
            for args in vectors(&m["channels"][name], "invalid") {
                let err = run(handler, &ctx, &args).expect_err(name);
                let payload = tail(&err);
                assert_eq!(payload["channel"], name, "{err}");
            }
            // Every `valid` vector passes validation: the unit-test shell has no installed legendary context, so the
            // answer is the op's fixed not-ready word and never the marker.
            for args in vectors(&m["channels"][name], "valid") {
                let err = run(handler, &ctx, &args).expect_err(name);
                assert!(!err.starts_with(IPC_INVALID_ARGS_MARKER), "{name}: {err}");
                assert!(err.ends_with(":not-ready"), "{name}: {err}");
            }
        }
        assert!(!router.queues.contains_key(LEGENDARY_SLICE));
    }

    #[test]
    fn native_manifest_shortcuts_channels_are_registered_in_the_shortcuts_slice() {
        let m = manifest();
        let channels = m["channels"].as_object().expect("channels object");
        let router = router();
        let mut shortcuts: Vec<&str> = channels
            .iter()
            .filter(|(_, spec)| spec["slice"] == SHORTCUTS_SLICE)
            .map(|(name, _)| name.as_str())
            .collect();
        shortcuts.sort_unstable();
        assert_eq!(
            shortcuts,
            [
                "addShortcut",
                "addToSteam",
                "isAddedToSteam",
                "removeFromSteam",
                "removeShortcut",
                "shortcutsExists"
            ]
        );
        let ctx = router.ctx();
        for name in shortcuts {
            // The shortcuts slice is invoke-only: no send queue exists for it.
            assert_eq!(m["channels"][name]["kind"], "invoke", "{name}");
            let handler = router.invoke_handler(name).expect(name);
            assert!(router.send_validator(name).is_none(), "{name}");
            for args in vectors(&m["channels"][name], "invalid") {
                let err = run(handler, &ctx, &args).expect_err(name);
                assert_eq!(tail(&err)["channel"], name, "{err}");
            }
            // The unit-test shell has no installed library, so a valid call is past the decode and fails on the
            // first read, before any file is touched.
            for args in vectors(&m["channels"][name], "valid") {
                let err = run(handler, &ctx, &args).expect_err(name);
                assert!(!err.starts_with(IPC_INVALID_ARGS_MARKER), "{name}: {err}");
                assert!(err.ends_with("not ready"), "{name}: {err}");
            }
        }
        assert!(!router.queues.contains_key(SHORTCUTS_SLICE));
    }

    #[test]
    fn native_manifest_settings_channels_are_registered_on_the_durable_settings_slice() {
        let m = manifest();
        let channels = m["channels"].as_object().expect("channels object");
        let router = router();
        let mut settings: Vec<&str> = channels
            .iter()
            .filter(|(_, spec)| spec["slice"] == SETTINGS_SLICE)
            .map(|(name, _)| name.as_str())
            .collect();
        settings.sort_unstable();
        assert_eq!(
            settings,
            [
                "changeLanguage",
                "changeTrayColor",
                "getGameSettings",
                "hasExecutable",
                "requestAppSettings",
                "requestGameSettings",
                "setSetting",
                "showUpdateSetting",
                "writeConfig"
            ]
        );
        let ctx = router.ctx();
        for name in settings {
            let spec = &m["channels"][name];
            if spec["kind"] == "send" {
                let validate = router.send_validator(name).expect(name);
                for args in vectors(spec, "valid") {
                    assert!(validate(&args).is_ok(), "{name}: {args:?}");
                }
                for args in vectors(spec, "invalid") {
                    assert!(validate(&args).is_err(), "{name}: {args:?}");
                }
                continue;
            }
            let handler = router.invoke_handler(name).expect(name);
            for args in vectors(spec, "invalid") {
                let err = run(handler, &ctx, &args).expect_err(name);
                assert_eq!(tail(&err)["channel"], name, "{err}");
            }
            // The unit-test shell has no engine context, so a valid read is past the decode and the
            // barrier on the router's own worker, and answers the fixed not-ready word; the runner's
            // read answers `null` for any failure. The two host questions need no context.
            for args in vectors(spec, "valid") {
                let answer = run(handler, &ctx, &args);
                if matches!(name, "showUpdateSetting" | "hasExecutable") {
                    assert!(matches!(answer, Ok(Value::Bool(_))), "{name}: {answer:?}");
                    continue;
                }
                if name == "getGameSettings" {
                    assert_eq!(answer, Ok(Value::Null), "{args:?}");
                    continue;
                }
                let err = answer.expect_err(name);
                assert!(err.ends_with(":not-ready"), "{name}: {err}");
            }
        }
        // Durable: a write the renderer has sent is not dropped at exit.
        assert!(router.queues[SETTINGS_SLICE].durable.is_some());
        assert!(ctx.settings_queue.get().is_some());
    }

    #[test]
    fn native_manifest_gog_channels_are_registered_in_the_gog_slice() {
        let m = manifest();
        let channels = m["channels"].as_object().expect("channels object");
        let router = router();
        let gog: Vec<&str> = channels
            .iter()
            .filter(|(_, spec)| spec["slice"] == GOG_SLICE)
            .map(|(name, _)| name.as_str())
            .collect();
        // 92.1-04's five GOG-only channels that need no GOG library state, 92.1-09's three that read the Rust library (`syncGOGSaves` and the
        // two Cyberpunk REDmod channels) and 92.1-13's sign-in pair: `authGOG` and the `logoutGOG` send. 98.2-04 adds the
        // `clearAchievementCache` send.
        assert_eq!(gog.len(), 11, "{gog:?}");
        for name in [
            "getGogdlVersion",
            "getGOGLinuxInstallersLangs",
            "getPrivateBranchPassword",
            "setPrivateBranchPassword",
            "getGogDiscounts",
            "syncGOGSaves",
            "getAvailableCyberpunkMods",
            "setCyberpunkModConfig",
            "authGOG",
            "logoutGOG",
            "clearAchievementCache",
        ] {
            assert!(gog.contains(&name), "{gog:?}");
        }
        let ctx = router.ctx();
        for name in gog {
            // The gog slice is invoke-only but for two sends, the sign-out (G-30-01) and the achievement cache clear, which
            // is why it has a send queue.
            if name == "logoutGOG" || name == "clearAchievementCache" {
                assert_eq!(m["channels"][name]["kind"], "send", "{name}");
                assert!(router.send_validator(name).is_some(), "{name}");
                // A send registered as an invoke fails silently (G-30-01): it must be absent from the invoke map.
                assert!(router.invoke_handler(name).is_none(), "{name}");
                continue;
            }
            assert_eq!(m["channels"][name]["kind"], "invoke", "{name}");
            let handler = router
                .invoke_handler(name)
                .unwrap_or_else(|| panic!("{name} has no handler"));
            assert!(router.send_validator(name).is_none(), "{name}");
            // Every `invalid` vector is rejected with the fixed invalid-args marker, whether or not the context is installed.
            for args in vectors(&m["channels"][name], "invalid") {
                let err = run(handler, &ctx, &args).expect_err(name);
                let payload = tail(&err);
                assert_eq!(payload["channel"], name, "{err}");
            }
            // Every `valid` vector passes validation: the unit-test shell has no installed GOG or info context, so the answer is the
            // op's fixed not-ready word and never the marker.
            for args in vectors(&m["channels"][name], "valid") {
                let err = run(handler, &ctx, &args).expect_err(name);
                assert!(!err.starts_with(IPC_INVALID_ARGS_MARKER), "{name}: {err}");
                assert!(err.ends_with(":not-ready"), "{name}: {err}");
            }
        }
        // The slice's one FIFO worker runs the sign-out send.
        assert!(router.queues.contains_key(GOG_SLICE));
        // `clearAchievementCache`'s vectors: one app name is valid, anything else is rejected.
        let validate = router.send_validator("clearAchievementCache").unwrap();
        for args in vectors(&m["channels"]["clearAchievementCache"], "valid") {
            assert!(
                matches!(validate(&args), Ok(SendPayload::GogClearAchievements(_))),
                "{args:?}"
            );
        }
        for args in vectors(&m["channels"]["clearAchievementCache"], "invalid") {
            assert!(validate(&args).is_err(), "{args:?}");
        }
        // `logoutGOG`'s own vectors: no argument is valid, anything sent is rejected (answered `Ok`, dropped and logged by name).
        let validate = router.send_validator("logoutGOG").unwrap();
        for args in vectors(&m["channels"]["logoutGOG"], "valid") {
            assert_eq!(validate(&args), Ok(SendPayload::GogLogout));
        }
        for args in vectors(&m["channels"]["logoutGOG"], "invalid") {
            assert!(validate(&args).is_err(), "{args:?}");
        }
    }

    #[test]
    fn native_manifest_get_sign_in_probe_outcomes_is_a_signin_invoke_answering_the_owners_map() {
        let m = manifest();
        let spec = &m["channels"]["getSignInProbeOutcomes"];
        assert_eq!(spec["kind"], "invoke");
        assert_eq!(spec["slice"], "signin");
        let router = router();
        let handler = router
            .invoke_handler("getSignInProbeOutcomes")
            .expect("getSignInProbeOutcomes has a handler");
        assert!(router.send_validator("getSignInProbeOutcomes").is_none());
        let ctx = router.ctx();
        // With no owner installed the map is empty: the pure getter answers `{}` and starts nothing.
        assert_eq!(run(handler, &ctx, &[]), Ok(json!({})));
        assert!(run(handler, &ctx, &[json!(1)]).is_err());
    }

    #[test]
    fn native_manifest_steamsvc_channels_are_registered_in_the_steamsvc_slice() {
        let m = manifest();
        let channels = m["channels"].as_object().expect("channels object");
        let router = router();
        let steamsvc: Vec<&str> = channels
            .iter()
            .filter(|(_, spec)| spec["slice"] == STEAMSVC_SLICE)
            .map(|(name, _)| name.as_str())
            .collect();
        for name in [
            "steamStartQR",
            "steamPollQR",
            "steamPollCredential",
            "steamStartCredentials",
            "steamSubmitGuard",
            "getSteamUserInfo",
            "checkSteamInstalled",
            "getSteamSyncedAt",
            "redeemSteamKey",
            "steamClientSetupStart",
            "steamClientSetupRecheck",
            "logoutSteam",
        ] {
            assert!(steamsvc.contains(&name), "{name}: {steamsvc:?}");
        }
        assert_eq!(steamsvc.len(), 12, "{steamsvc:?}");
        for name in steamsvc {
            // The steamsvc slice is invoke-only but for one send, the sign-out (G-30-01), which is why it has a
            // send queue.
            if name == "logoutSteam" {
                assert_eq!(m["channels"][name]["kind"], "send", "{name}");
                assert!(router.send_validator(name).is_some(), "{name}");
                // A send registered as an invoke fails silently (G-30-01): it must be absent from the invoke map.
                assert!(router.invoke_handler(name).is_none(), "{name}");
                continue;
            }
            assert_eq!(m["channels"][name]["kind"], "invoke", "{name}");
            assert!(
                router.invoke_handler(name).is_some(),
                "{name} has no handler"
            );
            assert!(router.send_validator(name).is_none(), "{name}");
        }
        assert!(router.queues.contains_key(STEAMSVC_SLICE));
    }

    /// 90.1-20 (D-06): the Steam install path's renderer reads, invoke-only on the `steaminstall` slice.
    const STEAMINSTALL_CHANNELS: &[&str] = &["getSteamUpdateInfo", "getSteamOptInDlc"];

    #[test]
    fn native_manifest_steaminstall_channels_are_registered_in_the_steaminstall_slice() {
        let m = manifest();
        let channels = m["channels"].as_object().expect("channels object");
        let router = router();
        let steaminstall: Vec<&str> = channels
            .iter()
            .filter(|(_, spec)| spec["slice"] == STEAMINSTALL_SLICE)
            .map(|(name, _)| name.as_str())
            .collect();
        for name in STEAMINSTALL_CHANNELS {
            assert!(steaminstall.contains(name), "{name}: {steaminstall:?}");
        }
        assert_eq!(
            steaminstall.len(),
            STEAMINSTALL_CHANNELS.len(),
            "{steaminstall:?}"
        );
        for name in steaminstall {
            // The steaminstall slice is invoke-only: no send queue exists for it.
            assert_eq!(m["channels"][name]["kind"], "invoke", "{name}");
            assert!(
                router.invoke_handler(name).is_some(),
                "{name} has no handler"
            );
            assert!(router.send_validator(name).is_none(), "{name}");
        }
        assert!(!router.queues.contains_key(STEAMINSTALL_SLICE));
    }

    /// 90.2-22 (D-06): the Steam launch path's renderer reads and adoption actions, invoke-only on the
    /// `steamlaunch` slice.
    const STEAMLAUNCH_CHANNELS: &[&str] = &[
        "steamDirectLaunchVerdict",
        "steamLaunchWithoutSteamOnce",
        "steamPlayHere",
        // 98.2-06: the renderer's Play, the launch body's native invoke.
        "launch",
        "steamAdoptionStatus",
        "steamAdoptionRestartNow",
        "steamAdoptionOpenSteam",
        "isSteamBottleEligible",
        "getSteamBridgeRoute",
        "steamBottleProvision",
        "steamBottleStatus",
        "persistBottleWineVersion",
        "listSteamLibraryTargets",
        "getSteamInstallAppTargets",
        "getSteamDeleteRoute",
        // 98.3-03: the three small Steam bridge channels (`steam_bridge_native`).
        "getSteamInstallSize",
        "setSteamBridgeUserRoute",
        "steamRemoveAllCopies",
    ];

    #[test]
    fn native_manifest_steamlaunch_channels_are_registered_in_the_steamlaunch_slice() {
        let m = manifest();
        let channels = m["channels"].as_object().expect("channels object");
        let router = router();
        let steamlaunch: Vec<&str> = channels
            .iter()
            .filter(|(_, spec)| spec["slice"] == STEAMLAUNCH_SLICE)
            .map(|(name, _)| name.as_str())
            .collect();
        for name in STEAMLAUNCH_CHANNELS {
            assert!(steamlaunch.contains(name), "{name}: {steamlaunch:?}");
        }
        assert_eq!(
            steamlaunch.len(),
            STEAMLAUNCH_CHANNELS.len(),
            "{steamlaunch:?}"
        );
        for name in steamlaunch {
            // The steamlaunch slice is invoke-only: no send queue exists for it.
            assert_eq!(m["channels"][name]["kind"], "invoke", "{name}");
            assert!(
                router.invoke_handler(name).is_some(),
                "{name} has no handler"
            );
            assert!(router.send_validator(name).is_none(), "{name}");
        }
        assert!(!router.queues.contains_key(STEAMLAUNCH_SLICE));
    }

    #[test]
    fn native_manifest_sideload_channels_are_registered_in_the_sideload_slice() {
        let m = manifest();
        let channels = m["channels"].as_object().expect("channels object");
        let router = router();
        let sideload: Vec<&str> = channels
            .iter()
            .filter(|(_, spec)| spec["slice"] == SIDELOAD_SLICE)
            .map(|(name, _)| name.as_str())
            .collect();
        // The sideload slice's one native channel is the `addNewApp` send: a FIFO worker, a strict validator, no invoke handler.
        assert_eq!(sideload, vec!["addNewApp"]);
        assert_eq!(m["channels"]["addNewApp"]["kind"], "send");
        assert!(router.send_validator("addNewApp").is_some());
        assert!(router.invoke_handler("addNewApp").is_none());
        assert!(router.queues.contains_key(SIDELOAD_SLICE));
        // A payload that fails the strict schema is dropped before any queue: the route answers `Ok` and runs nothing.
        assert_eq!(
            router.route_send("addNewApp", &[json!({ "runner": "gog" })]),
            Some(Ok(()))
        );
        assert_eq!(router.route_send("addNewApp", &[]), Some(Ok(())));
    }

    /// 92.3-15 (D-21): the Amazon-only channels, invoke-only on the `nile` slice.
    const NILE_CHANNELS: &[&str] = &[
        "getAmazonLoginData",
        "authAmazon",
        "logoutAmazon",
        "getAmazonUserInfo",
        "getNileVersion",
    ];

    #[test]
    fn native_manifest_nile_channels_are_registered_in_the_nile_slice() {
        let m = manifest();
        let channels = m["channels"].as_object().expect("channels object");
        let router = router();
        let nile: Vec<&str> = channels
            .iter()
            .filter(|(_, spec)| spec["slice"] == NILE_SLICE)
            .map(|(name, _)| name.as_str())
            .collect();
        for name in NILE_CHANNELS {
            assert!(nile.contains(name), "{name}: {nile:?}");
        }
        assert_eq!(nile.len(), NILE_CHANNELS.len(), "{nile:?}");
        for name in nile {
            // The nile slice is invoke-only: no send queue exists for it.
            assert_eq!(m["channels"][name]["kind"], "invoke", "{name}");
            assert!(
                router.invoke_handler(name).is_some(),
                "{name} has no handler"
            );
            assert!(router.send_validator(name).is_none(), "{name}");
        }
        assert!(!router.queues.contains_key(NILE_SLICE));
        // Every `invalid` vector is rejected with the fixed invalid-args marker, and every `valid` one passes validation (the unit-test
        // shell has no installed nile context, so the answer is the fixed not-ready word and never the marker).
        let ctx = router.ctx();
        for name in NILE_CHANNELS {
            let handler = router.invoke_handler(name).expect(name);
            for args in vectors(&m["channels"][*name], "invalid") {
                let err = run(handler, &ctx, &args).expect_err(name);
                assert_eq!(tail(&err)["channel"], *name, "{err}");
            }
            for args in vectors(&m["channels"][*name], "valid") {
                let err = run(handler, &ctx, &args).expect_err(name);
                assert!(!err.starts_with(IPC_INVALID_ARGS_MARKER), "{name}: {err}");
                assert!(err.ends_with(":not-ready"), "{name}: {err}");
            }
        }
    }

    /// The app-shell channels the manifest holds besides `openExternalUrl`, `getHeroicVersion` and `getDefaultSavePath` (which older
    /// phases registered): Phase 98's pass-throughs, answered through the host's `app_call` seam.
    const APP_SHELL_PASSTHROUGH_CHANNELS: &[&str] = &[
        "clipboardReadText",
        "clipboardWriteText",
        "getMaxCpus",
        "getAppManagementStatus",
        "getLoginBackground",
        "getCurrentChangelog",
        "getLatestReleases",
        "openDialog",
        "openAppManagementSettings",
        "openKofiPage",
        "openLoginPage",
        "openWinePrefixFAQ",
        "openSidInfoPage",
        "openWebviewPage",
        "notify",
        "lock",
        "unlock",
        "relaunchApp",
        "quit",
        "frontendReady",
        "dialogDisplayed",
        // Phase 98.2 (98.2-04): the renderer's cancel of a Wine or EOS overlay install.
        "abort",
        // Phase 98 (98-07): the in-app store embed's ten channels (nine invokes and the bounds send).
        "storeEmbedOpen",
        "storeEmbedSetBounds",
        "storeEmbedHide",
        "storeEmbedShow",
        "storeEmbedClose",
        "storeEmbedBack",
        "storeEmbedForward",
        "storeEmbedReload",
        "storeEmbedNavigate",
        "storeEmbedTakeNavEvents",
    ];

    #[test]
    fn native_manifest_app_shell_passthrough_channels_are_registered_in_the_app_shell_slice() {
        let m = manifest();
        let channels = m["channels"].as_object().expect("channels object");
        let router = router();
        let app_shell: Vec<&str> = channels
            .iter()
            .filter(|(_, spec)| spec["slice"] == APP_SHELL_SLICE)
            .map(|(name, _)| name.as_str())
            .collect();
        for name in APP_SHELL_PASSTHROUGH_CHANNELS {
            assert!(app_shell.contains(name), "{name}: {app_shell:?}");
            let spec = &m["channels"][*name];
            match spec["kind"].as_str() {
                Some("invoke") => {
                    assert!(
                        router.invoke_handler(name).is_some(),
                        "{name} has no handler"
                    );
                    assert!(router.send_validator(name).is_none(), "{name}");
                }
                Some("send") => {
                    assert!(router.send_validator(name).is_some(), "{name}");
                    assert!(router.invoke_handler(name).is_none(), "{name}");
                }
                other => panic!("{name}: unexpected kind {other:?}"),
            }
        }
        // Every invalid vector is refused with the fixed marker naming the channel, and every valid one passes validation.
        let ctx = router.ctx();
        for name in APP_SHELL_PASSTHROUGH_CHANNELS {
            let spec = &m["channels"][*name];
            if spec["kind"] == "send" {
                let validate = router.send_validator(name).expect(name);
                for args in vectors(spec, "invalid") {
                    assert!(validate(&args).is_err(), "{name} accepted {args:?}");
                }
                for args in vectors(spec, "valid") {
                    assert!(validate(&args).is_ok(), "{name} rejected {args:?}");
                }
                continue;
            }
            let handler = router.invoke_handler(name).expect(name);
            for args in vectors(spec, "invalid") {
                let err = run(handler, &ctx, &args).expect_err(name);
                assert_eq!(tail(&err)["channel"], *name, "{err}");
            }
            for args in vectors(spec, "valid") {
                // The recording host cannot reach the app, so a valid call answers its documented degraded value, never the marker.
                if let Err(e) = run(handler, &ctx, &args) {
                    assert!(!e.starts_with(IPC_INVALID_ARGS_MARKER), "{name}: {e}");
                }
            }
        }
    }

    #[test]
    fn open_webview_page_applies_the_open_external_url_policy_and_nothing_else() {
        let router = router();
        let webview = router.send_validator("openWebviewPage").expect("a route");
        let external = router.send_validator("openExternalUrl").expect("a route");
        for url in [
            "https://example.com/a",
            "steam://rungameid/220",
            "mailto:a@b.c",
            "file:///etc/passwd",
            "javascript:alert(1)",
            "https://",
            "",
        ] {
            assert_eq!(webview(&[json!(url)]), external(&[json!(url)]), "{url}");
        }
        for args in [
            vec![],
            vec![Value::Null],
            vec![json!("https://a"), json!("b")],
        ] {
            assert_eq!(webview(&args), external(&args), "{args:?}");
        }
    }

    /// A host for the `quit` channel: answers the message box as told and records each operation in order.
    struct QuitHost {
        ops: Arc<Mutex<Vec<&'static str>>>,
        answer: Value,
    }

    impl NativeHost for QuitHost {
        fn open_url(&self, _url: String) {}

        fn reveal_path(&self, _path: String) {}

        fn app_call(&self, op: AppOp, _args: Vec<Value>) -> Result<Value, String> {
            match op {
                AppOp::DialogMessage => {
                    self.ops.lock().unwrap().push("dialog");
                    Ok(self.answer.clone())
                }
                AppOp::ExitApp => {
                    self.ops.lock().unwrap().push("exit");
                    Ok(Value::Null)
                }
                _ => Err("not faked".to_string()),
            }
        }
    }

    /// Reads that say a download is running, so the quit asks.
    struct BusyReads;

    impl quit_native::QuitReads for BusyReads {
        fn downloads_running(&self) -> Result<Value, String> {
            Ok(json!(true))
        }
        fn bridge_hosting(&self) -> Result<Value, String> {
            Ok(json!(false))
        }
        fn games_running(&self) -> Result<Value, String> {
            Ok(json!(false))
        }
        fn running_games(&self) -> Result<Value, String> {
            Ok(json!([]))
        }
        fn game_title(&self, _runner: &str, _key: &str) -> Result<Value, String> {
            Ok(Value::Null)
        }
        fn mark_quitting(&self) -> Result<(), String> {
            Ok(())
        }
        fn kill_tracked(&self) -> Result<u32, String> {
            Ok(0)
        }
    }

    /// A router over `NativeCtx::for_tests` (no `SidecarState` anywhere) whose quit reads are `reads`.
    fn quit_router(
        answer: Value,
        reads: Option<Arc<dyn quit_native::QuitReads>>,
    ) -> (NativeRouter, Arc<Mutex<Vec<&'static str>>>) {
        let ops = Arc::new(Mutex::new(Vec::new()));
        let host = QuitHost {
            ops: Arc::clone(&ops),
            answer,
        };
        let mut ctx = NativeCtx::for_tests(Arc::new(host), None);
        if let Some(reads) = reads {
            ctx.quit_reads = reads;
        }
        (
            NativeRouter::with_shutdown(Arc::new(ctx), Shutdown::new()),
            ops,
        )
    }

    /// Waits until `ops` holds `wanted` entries, then lets a stray extra one land; answers what it saw.
    fn quit_ops_after(ops: &Arc<Mutex<Vec<&'static str>>>, wanted: usize) -> Vec<&'static str> {
        let deadline = std::time::Instant::now() + Duration::from_secs(5);
        while ops.lock().unwrap().len() < wanted && std::time::Instant::now() < deadline {
            thread::sleep(Duration::from_millis(10));
        }
        thread::sleep(Duration::from_millis(100));
        ops.lock().unwrap().clone()
    }

    #[test]
    fn sidecar_absent_quit_channel_asks_and_exits() {
        let (router, ops) = quit_router(json!(1), Some(Arc::new(BusyReads)));
        assert_eq!(router.route_send("quit", &[]), Some(Ok(())));
        assert_eq!(quit_ops_after(&ops, 2), vec!["dialog", "exit"]);
    }

    #[test]
    fn sidecar_absent_quit_channel_stays_when_the_answer_is_no() {
        let (router, ops) = quit_router(json!(0), Some(Arc::new(BusyReads)));
        assert_eq!(router.route_send("quit", &[]), Some(Ok(())));
        assert_eq!(quit_ops_after(&ops, 2), vec!["dialog"]);
    }

    #[test]
    fn sidecar_absent_quit_channel_with_nothing_running_exits() {
        let (router, ops) = quit_router(json!(1), None);
        assert_eq!(router.route_send("quit", &[]), Some(Ok(())));
        assert_eq!(quit_ops_after(&ops, 1), vec!["exit"]);
    }

    #[test]
    fn a_quit_send_with_an_argument_is_refused_and_asks_nothing() {
        let (router, ops) = quit_router(json!(1), Some(Arc::new(BusyReads)));
        for args in [
            vec![json!("x")],
            vec![Value::Null],
            vec![json!("x"), json!("y")],
        ] {
            assert_eq!(router.route_send("quit", &args), Some(Ok(())));
        }
        assert!(quit_ops_after(&ops, 1).is_empty());
    }

    #[test]
    fn a_valid_open_webview_page_reaches_the_host_and_a_file_url_never_does() {
        let (router, opened) = recording_router();
        assert_eq!(
            router.route_send("openWebviewPage", &[json!("file:///etc/passwd")]),
            Some(Ok(()))
        );
        assert_eq!(
            router.route_send("openWebviewPage", &[json!("https://example.com/notes")]),
            Some(Ok(()))
        );
        let (url, thread_name) = opened.recv_timeout(Duration::from_secs(5)).unwrap();
        assert_eq!(url, "https://example.com/notes");
        assert_eq!(thread_name.as_deref(), Some("native-open-url"));
        assert!(opened.recv_timeout(Duration::from_millis(100)).is_err());
    }

    #[test]
    fn each_fixed_page_send_reaches_the_host_with_its_url_through_the_router() {
        let (router, opened) = recording_router();
        for (channel, url) in [
            ("openLoginPage", "https://legendary.gl/epiclogin"),
            ("openKofiPage", "https://ko-fi.com/gamelib"),
            ("openWinePrefixFAQ", "https://wiki.winehq.org/FAQ#Wineprefixes"),
            (
                "openSidInfoPage",
                "https://github.com/Heroic-Games-Launcher/HeroicGamesLauncher/wiki/How-To:-Epic-Alternative-Login",
            ),
        ] {
            assert_eq!(router.route_send(channel, &[]), Some(Ok(())), "{channel}");
            let (opened_url, _) = opened.recv_timeout(Duration::from_secs(5)).unwrap();
            assert_eq!(opened_url, url, "{channel}");
            // An argument is refused (a send that fails validation is dropped with `Ok`) and opens nothing.
            assert_eq!(
                router.route_send(channel, &[json!("https://evil.example")]),
                Some(Ok(()))
            );
        }
        assert!(opened.recv_timeout(Duration::from_millis(100)).is_err());
    }

    #[test]
    fn the_default_app_call_answers_the_fixed_not_ready_error() {
        let host = RecordingHost {
            tx: mpsc_channel().0,
        };
        assert_eq!(
            host.app_call(AppOp::ClipboardRead, Vec::new()),
            Err(APP_NOT_READY.to_string())
        );
        assert_eq!(APP_NOT_READY, "app:not-ready");
    }

    #[test]
    fn native_manifest_send_slice_matches_the_router_slice() {
        let m = manifest();
        let channels = m["channels"].as_object().expect("channels object");
        let router = router();
        for (name, spec) in channels {
            if spec["kind"] == "send" {
                let route = router
                    .send
                    .get(name.as_str())
                    .unwrap_or_else(|| panic!("{name} has no send route"));
                assert_eq!(spec["slice"], route.slice, "{name}");
                assert!(router.queues.contains_key(route.slice), "{name}");
            }
        }
    }

    #[test]
    fn a_valid_open_external_url_reaches_the_host_on_the_opener_thread() {
        let (router, opened) = recording_router();
        let outcome = router.route_send("openExternalUrl", &[json!("https://example.com/a")]);
        assert_eq!(outcome, Some(Ok(())));
        let (url, thread_name) = opened.recv_timeout(Duration::from_secs(5)).unwrap();
        assert_eq!(url, "https://example.com/a");
        assert_eq!(thread_name.as_deref(), Some("native-open-url"));
        assert_ne!(
            thread_name.as_deref(),
            thread::current().name(),
            "the opener must not run on the caller's thread"
        );
    }

    #[test]
    fn a_file_url_is_dropped_with_ok_and_never_reaches_the_host() {
        let (router, opened) = recording_router();
        for args in [
            vec![json!("file:///etc/passwd")],
            vec![],
            vec![Value::Null],
            vec![json!("https://a"), json!("extra")],
        ] {
            assert_eq!(router.route_send("openExternalUrl", &args), Some(Ok(())));
        }
        // A valid send queued behind them is the first thing the host sees.
        assert_eq!(
            router.route_send("openExternalUrl", &[json!("https://example.com")]),
            Some(Ok(()))
        );
        let (url, _) = opened.recv_timeout(Duration::from_secs(5)).unwrap();
        assert_eq!(url, "https://example.com");
        assert!(opened.recv_timeout(Duration::from_millis(100)).is_err());
    }

    #[test]
    fn native_rejection_never_echoes_an_argument() {
        let sentinel = "SENTINEL-secret-token-9f3a";
        let args = vec![Value::String(sentinel.to_string())];
        let err = run(native_handlers::get_heroic_version, &router().ctx(), &args).unwrap_err();
        assert!(!err.contains(sentinel), "argument value leaked: {err}");
        assert!(err.starts_with(IPC_INVALID_ARGS_MARKER));
    }

    #[test]
    fn get_heroic_version_extra_element_is_too_big_at_the_root() {
        let err = run(
            native_handlers::get_heroic_version,
            &router().ctx(),
            &[Value::Null],
        )
        .unwrap_err();
        let payload = tail(&err);
        assert_eq!(payload["paths"], json!(["(args)"]));
        assert_eq!(payload["codes"], json!(["too_big"]));
    }

    #[test]
    fn get_heroic_version_answers_cargo_pkg_version() {
        let v = run(native_handlers::get_heroic_version, &router().ctx(), &[]).unwrap();
        assert_eq!(v, Value::String(env!("CARGO_PKG_VERSION").to_string()));
        assert_eq!(native_handlers::app_version(), env!("CARGO_PKG_VERSION"));
    }

    fn job(channel: &'static str, url: &str) -> NativeSendJob {
        NativeSendJob {
            channel,
            payload: SendPayload::Url(url.to_string()),
        }
    }

    fn collect(rx: &Receiver<String>, n: usize) -> Vec<String> {
        (0..n)
            .map(|_| rx.recv_timeout(Duration::from_secs(5)).unwrap())
            .collect()
    }

    #[test]
    fn slice_queue_runs_fifty_jobs_in_enqueue_order() {
        let (done_tx, done_rx) = mpsc_channel::<String>();
        let queue = spawn_slice_worker("fifo-test", Shutdown::new(), move |job| {
            let _ = done_tx.send(url_of(&job));
            Ok(())
        });
        let want: Vec<String> = (0..50)
            .map(|i| format!("https://example.com/{i}"))
            .collect();
        for url in &want {
            queue.enqueue(job("openExternalUrl", url)).unwrap();
        }
        assert_eq!(collect(&done_rx, 50), want);
    }

    #[test]
    fn slice_queue_enqueue_does_not_wait_for_a_blocked_handler() {
        // The defect class: a send handled on the main thread froze the UI. Enqueueing must return
        // while the worker is stuck inside a job.
        let (release_tx, release_rx) = mpsc_channel::<()>();
        let (done_tx, done_rx) = mpsc_channel::<String>();
        let queue = spawn_slice_worker("block-test", Shutdown::new(), move |job| {
            let _ = release_rx.recv();
            let _ = done_tx.send(url_of(&job));
            Ok(())
        });
        let started = std::time::Instant::now();
        for url in ["a", "b", "c"] {
            queue.enqueue(job("openExternalUrl", url)).unwrap();
        }
        assert!(
            started.elapsed() < Duration::from_millis(500),
            "enqueue must not block on the handler"
        );
        for _ in 0..3 {
            release_tx.send(()).unwrap();
        }
        assert_eq!(collect(&done_rx, 3), ["a", "b", "c"]);
    }

    #[test]
    fn slice_queue_keeps_going_after_a_failed_job() {
        let (done_tx, done_rx) = mpsc_channel::<String>();
        let queue = spawn_slice_worker("fail-test", Shutdown::new(), move |job| {
            let _ = done_tx.send(url_of(&job));
            if url_of(&job) == "broken" {
                Err("handler failed".into())
            } else {
                Ok(())
            }
        });
        queue.enqueue(job("openExternalUrl", "broken")).unwrap();
        queue.enqueue(job("openExternalUrl", "after")).unwrap();
        assert_eq!(collect(&done_rx, 2), ["broken", "after"]);
    }

    #[test]
    fn slice_queue_keeps_going_after_a_panicking_job() {
        let (done_tx, done_rx) = mpsc_channel::<String>();
        let queue = spawn_slice_worker("panic-test", Shutdown::new(), move |job| {
            if url_of(&job) == "boom" {
                panic!("handler panicked");
            }
            let _ = done_tx.send(url_of(&job));
            Ok(())
        });
        queue.enqueue(job("openExternalUrl", "boom")).unwrap();
        queue.enqueue(job("openExternalUrl", "after")).unwrap();
        assert_eq!(collect(&done_rx, 1), ["after"]);
    }

    #[test]
    fn a_native_queue_and_the_sidecar_send_queue_each_keep_their_own_order() {
        // No order across the two queues is asserted (D-02): each only preserves its own.
        let (native_tx, native_rx) = mpsc_channel::<String>();
        let native = spawn_slice_worker("interleave-test", Shutdown::new(), move |job| {
            let _ = native_tx.send(url_of(&job));
            Ok(())
        });
        let (sidecar_tx, sidecar_rx) = mpsc_channel::<String>();
        let sidecar = crate::relay_commands::spawn_send_writer(move |req| {
            let _ = sidecar_tx.send(req.channel.clone());
            Ok(())
        });
        for i in 0..20 {
            native
                .enqueue(job("openExternalUrl", &format!("n{i}")))
                .unwrap();
            sidecar
                .send(crate::SidecarRpcRequest {
                    id: i.to_string(),
                    kind: "send",
                    channel: format!("s{i}"),
                    args: Vec::new(),
                })
                .unwrap();
        }
        let want = |p: &str| (0..20).map(|i| format!("{p}{i}")).collect::<Vec<_>>();
        assert_eq!(collect(&native_rx, 20), want("n"));
        assert_eq!(collect(&sidecar_rx, 20), want("s"));
    }

    const BLOCKED_URL: &str = "https://blocked.example/";

    /// A host whose `open_url` blocks until released, for `BLOCKED_URL` only.
    struct BlockingHost {
        tx: Sender<String>,
        release: std::sync::Mutex<Receiver<()>>,
    }

    impl NativeHost for BlockingHost {
        fn open_url(&self, url: String) {
            let blocks = url == BLOCKED_URL;
            let _ = self.tx.send(url);
            if blocks {
                let _ = self.release.lock().unwrap().recv();
            }
        }

        fn reveal_path(&self, _path: String) {}
    }

    #[test]
    fn a_blocked_open_url_does_not_stall_the_next_open_external_url() {
        // Pitfall 3 / D-UAT-19: on Windows `open_url` blocks while the OS shows a dialog. The
        // handler hands the URL to its own short-lived thread, so the slice worker moves on.
        let (tx, opened) = mpsc_channel::<String>();
        let (release_tx, release_rx) = mpsc_channel::<()>();
        let host = BlockingHost {
            tx,
            release: std::sync::Mutex::new(release_rx),
        };
        let router = NativeRouter::with_shutdown(ctx_of(host), Shutdown::new());
        for url in [BLOCKED_URL, "https://next.example/"] {
            assert_eq!(
                router.route_send("openExternalUrl", &[json!(url)]),
                Some(Ok(()))
            );
        }
        // Each URL runs on its own opener thread, so which of the two reaches the host first is
        // not specified; that both do, while the blocked one is still blocked, is.
        let mut seen: Vec<String> = (0..2)
            .filter_map(|_| opened.recv_timeout(Duration::from_secs(1)).ok())
            .collect();
        let _ = release_tx.send(());
        seen.sort();
        assert_eq!(
            seen,
            [BLOCKED_URL, "https://next.example/"],
            "the second URL must reach the host while the first open_url is still blocked"
        );
    }

    #[test]
    fn the_worker_holds_a_registrant_only_while_a_job_runs_and_drops_jobs_after_cancel() {
        let shutdown = Shutdown::new();
        let (started_tx, started_rx) = mpsc_channel::<()>();
        let (release_tx, release_rx) = mpsc_channel::<()>();
        let (ran_tx, ran_rx) = mpsc_channel::<String>();
        let queue = spawn_slice_worker("shutdown-test", shutdown.clone(), move |job| {
            let _ = ran_tx.send(url_of(&job));
            if url_of(&job) == "first" {
                let _ = started_tx.send(());
                let _ = release_rx.recv();
            }
            Ok(())
        });
        queue.enqueue(job("openExternalUrl", "first")).unwrap();
        started_rx.recv_timeout(Duration::from_secs(5)).unwrap();
        // The job is running, so the slice is registered: the drain cancels the token and times out
        // naming it.
        assert_eq!(shutdown.drain(Duration::from_millis(50)), ["shutdown-test"]);
        queue.enqueue(job("openExternalUrl", "second")).unwrap();
        release_tx.send(()).unwrap();
        assert_eq!(collect(&ran_rx, 1), ["first"]);
        assert!(
            ran_rx.recv_timeout(Duration::from_millis(200)).is_err(),
            "a job queued after the token was cancelled must be dropped"
        );
        assert!(shutdown.drain(Duration::from_secs(2)).is_empty());
    }

    #[test]
    fn a_durable_slice_runs_its_queued_jobs_after_the_drain_starts_and_the_drain_waits_for_them() {
        let shutdown = Shutdown::new();
        let (started_tx, started_rx) = mpsc_channel::<()>();
        let (release_tx, release_rx) = mpsc_channel::<()>();
        let (ran_tx, ran_rx) = mpsc_channel::<String>();
        let queue = spawn_slice_worker_with("durable-test", shutdown.clone(), true, move |job| {
            let _ = ran_tx.send(url_of(&job));
            if url_of(&job) == "first" {
                let _ = started_tx.send(());
                let _ = release_rx.recv();
            }
            Ok(())
        });
        queue.enqueue(job("storeSet", "first")).unwrap();
        started_rx.recv_timeout(Duration::from_secs(5)).unwrap();
        queue.enqueue(job("storeSet", "second")).unwrap();
        // The first job blocks (its enqueue registrant and the worker's), the second is queued
        // behind it (its own): the drain cancels the token and names the slice for all three.
        assert_eq!(
            shutdown.drain(Duration::from_millis(50)),
            ["durable-test", "durable-test", "durable-test"]
        );
        release_tx.send(()).unwrap();
        assert_eq!(collect(&ran_rx, 2), ["first", "second"]);
        assert!(shutdown.drain(Duration::from_secs(2)).is_empty());
    }

    #[test]
    fn sanitise_path_matches_the_ts_rules() {
        assert_eq!(sanitise_path("(args)"), "(args)");
        assert_eq!(sanitise_path("a.b-c_d"), "a.b-c_d");
        assert_eq!(sanitise_path("a b\n"), "a?b?");
        assert_eq!(sanitise_path(&"x".repeat(100)).len(), 64);
        assert_eq!(sanitise_path("0.name"), "0.name");
    }

    #[test]
    fn invalid_args_cuts_a_hostile_channel_name() {
        let err = invalid_args(&"c\u{1b}".repeat(100), &["a.b"], &["too_big"]);
        let payload = tail(&err);
        let channel = payload["channel"].as_str().unwrap();
        assert!(channel.chars().count() <= 64);
        assert!(channel.chars().all(|c| c.is_ascii_graphic() || c == ' '));
    }
}
