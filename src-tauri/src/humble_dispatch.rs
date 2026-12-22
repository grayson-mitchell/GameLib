//! The shell's side of the Humble Bundle services (Phase 94, SVC-04): the one [`HumbleCtx`] and the
//! `humble` native channels, over the Tauri-free `gamelib-humble` crate.
//!
//! D-20: one `Arc<HumbleCtx>` is built in `run_setup` right after the store host opens, from the
//! shell's own user-data folder, `SystemClock`, the platform, the process-wide
//! `gamelib_core::shutdown::global()`, the shell's [`FrontendEmitter`] and a log sink that writes
//! fixed text only. Building it spawns nothing and waits on nothing; an op before [`install`] answers
//! `<op>:not-ready`. Every op runs inside the crate's `guarded` wrapper (a shutdown registrant raced
//! against the token).
//!
//! D-16/D-19: the two read-only channels here (`humbleGetGiftedAt`, `humbleGetOwnershipOverrides`)
//! are native, so the renderer reaches Rust directly and the sidecar registers neither. Rust only
//! reads the two stores through the StoreHost; the TypeScript library still writes them through the
//! sidecar's mirror, so each file has one writer.
//!
//! D-20 seams: the context also carries the crate's [`HumbleUi`] ([`ShellHumbleUi`]: the OS notification
//! through `notification_show::show_notification` and a `send` frame through
//! `engine_dispatch::observe_shell_frame`, the same delivery paths the engine uses) and the i18n
//! [`Catalog`], loaded once at install from the bundled `locales` folder in the user's language.
//!
//! T-28-04 / T-94-23 / T-94-24: nothing here formats an argument into a log line or an error.

use super::*;

use std::path::Path;

use gamelib_core::clock::SystemClock;
use gamelib_core::emitter::FrontendEmitter;
use gamelib_humble::ctx::{HostZone, HumbleCtx, HumbleLog, HumbleUi, Platform};
use gamelib_humble::http::ReqwestHttp;
use gamelib_i18n::Catalog;
use gamelib_log::TzOffset;
use gamelib_store::host::StoreHost;

/// The one context, set once by [`install`].
static HUMBLE_CTX: OnceLock<Arc<HumbleCtx>> = OnceLock::new();

/// The installed context, or `None` before [`install`] (and in a unit test that built its own).
pub(crate) fn humble_ctx() -> Option<&'static Arc<HumbleCtx>> {
    HUMBLE_CTX.get()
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

/// The crate's diagnostic lines, into `gamelib.log`. A line is fixed text (see [`HumbleLog`]), so it
/// is a category in the sense of the shell's log gate; the level is carried by the text's prefix, the
/// way `shell_log_level` reads it.
struct ShellHumbleLog;

/// The text written for one crate line: `humble: <line>`, with the prefix the shell's level reader
/// understands for a warning or an error.
fn log_text(level: &str, line: &str) -> String {
    match level {
        "warn" => format!("WARN: humble: {line}"),
        "error" => format!("FATAL: humble: {line}"),
        _ => format!("humble: {line}"),
    }
}

impl HumbleLog for ShellHumbleLog {
    fn info(&self, line: &str) {
        shell_log(&log_text("info", line));
    }

    fn warn(&self, line: &str) {
        shell_log(&log_text("warn", line));
    }

    fn error(&self, line: &str) {
        shell_log(&log_text("error", line));
    }
}

/// One way the shell reaches the operator or takes an op's frame, as a plain function so a test can record
/// what the [`ShellHumbleUi`] did without an `AppHandle`.
type NotifySink = Box<dyn Fn(&str, &str) + Send + Sync>;
type FrameSink = Box<dyn Fn(&str, Vec<Value>) + Send + Sync>;

/// The shell's [`HumbleUi`] (D-20): what a Humble op says to the operator and to the sign-in owner.
///
/// - `notify` is the OS notification through `notification_show::show_notification`, the one delivery
///   path `Notification.show()`, the steampoll host and the engine share, with the title and body
///   unchanged.
/// - `send_shell_frame` hands a `send` frame to `engine_dispatch::observe_shell_frame`: the sign-in
///   owner observes it, or it is dropped.
///
/// Nothing here logs a title, a body or an argument (a title can carry a game name).
pub(crate) struct ShellHumbleUi {
    notify: NotifySink,
    frames: FrameSink,
}

impl ShellHumbleUi {
    /// The production sinks over the app handle.
    pub(crate) fn for_app(app: &AppHandle) -> ShellHumbleUi {
        let notify_app = app.clone();
        ShellHumbleUi {
            notify: Box::new(move |title, body| {
                if notification_show::show_notification(&notify_app, Some(title), Some(body))
                    .is_err()
                {
                    shell_log("humble notification could not be shown");
                }
            }),
            frames: Box::new(engine_dispatch::observe_shell_frame),
        }
    }

    /// A UI whose sinks are the given functions, for a test.
    #[cfg(test)]
    pub(crate) fn with_sinks(notify: NotifySink, frames: FrameSink) -> ShellHumbleUi {
        ShellHumbleUi { notify, frames }
    }
}

impl HumbleUi for ShellHumbleUi {
    fn notify(&self, title: &str, body: &str) {
        (self.notify)(title, body);
    }

    fn send_shell_frame(&self, channel: &str, args: Vec<Value>) {
        (self.frames)(channel, args);
    }
}

/// The latest instant the shell's lookup answers for: 9999-12-01T00:00:00Z, inside `jiff`'s range.
const ZONE_LOOKUP_LAST_MS: i64 = 253_399_622_400_000;

/// The host's time zone, read from the system at the instant asked (D-94-15): the shell answers "what
/// offset applies at this instant" through the same `jiff` system-zone lookup the log writer stamps its
/// lines with. The classifier asks for the offset at a zone-less expiry's own date (quick 261128-22q),
/// so a daylight-saving host reads a winter expiry with its winter offset whatever the season of the
/// sync. Two clamps are accepted limits:
/// - before 1970 reads the 1970 offset; Humble's dates are decades later.
/// - past 9999-12-01 reads that instant's offset. Without this clamp the lookup answers UTC there,
///   which the offset-now rule never did.
struct ShellHostZone;

impl HostZone for ShellHostZone {
    fn offset_east_secs_at(&self, utc_ms: i64) -> i32 {
        // `SystemTz` takes an unsigned instant and answers minutes.
        let clamped = utc_ms.clamp(0, ZONE_LOOKUP_LAST_MS);
        gamelib_log::SystemTz.offset_minutes(u64::try_from(clamped).unwrap_or(0)) * 60
    }
}

/// The catalog notice text is rendered through, loaded from `locales_dir` in `language` (a shipped
/// code or BCP-47 tag; `en` when `None`). It never fails: a missing or malformed file leaves the
/// catalog empty and every notice renders its default text. Read once at install, so a language
/// changed while GameLib runs reaches Humble notices on the next start.
pub(crate) fn load_catalog(locales_dir: &Path, language: Option<&str>) -> Arc<Catalog> {
    Arc::new(Catalog::load(locales_dir, language.unwrap_or("en")))
}

/// Builds the context from its parts. Split from [`install`] so a unit test can build one over a fake
/// home. Nothing here spawns, connects or waits.
pub(crate) fn build_ctx(
    host: Arc<StoreHost>,
    user_data: &Path,
    platform: Platform,
    emitter: Arc<dyn FrontendEmitter>,
    log: Arc<dyn HumbleLog>,
    shutdown: gamelib_core::shutdown::Shutdown,
) -> HumbleCtx {
    HumbleCtx::new(
        host,
        user_data.to_path_buf(),
        Arc::new(SystemClock),
        platform,
        shutdown,
        // Every Humble and Steam-store request: no redirect on a Humble one (Pitfall 5). Building it
        // makes no request and no client; the clients are built on first use, after the rustls
        // provider the shell installs at the top of `main()`.
        Arc::new(ReqwestHttp::new()),
    )
    .with_emitter(emitter)
    .with_log(log)
    .with_zone(Arc::new(ShellHostZone))
}

/// Builds the one context and stores it. Called from `run_setup` after the store host opened and
/// before the sidecar is spawned. A second call is ignored (the first context stays).
pub(crate) fn install(app: &AppHandle, user_data: &Path) {
    let mut ctx = build_ctx(
        Arc::clone(store_boot::host()),
        user_data,
        platform(),
        Arc::new(steampoll_dispatch::TauriFrontendEmitter(app.clone())),
        Arc::new(ShellHumbleLog),
        gamelib_core::shutdown::global().clone(),
    )
    .with_ui(Arc::new(ShellHumbleUi::for_app(app)))
    // D-26 (94-26): every server-action post goes through the hidden Humble webview.
    // 98.5-35: behind a gate that answers `Offline` at once, because an offline page load raises no event.
    .with_action(Arc::new(humble_action_transport::OfflineGate::new(
        Arc::new(humble_action_transport::ShellActionTransport::new(
            app.clone(),
        )),
        connectivity_native::humble_offline_check(),
    )))
    // D-24: the sign-in watch, the CSRF backfill and the disconnect wipe drive the Humble login webview.
    .with_login(Arc::new(humble_login::ShellLoginWindow::new(app.clone())))
    // D-18: the Keychain (or the dev vault, in a dev run that asks for it) behind the secret owner.
    .with_secrets(humble_secrets::secret_source());
    // The same locales folder and language the steampoll host renders its notifications from.
    let (app_root, asset_dir) = steampoll_dispatch::app_root_and_asset_dir(app);
    let language = gamelib_steampoll::profile::SidecarProfile::current()
        .and_then(|profile| profile.language());
    ctx.catalog = Some(load_catalog(
        &app_root.join(asset_dir).join("locales"),
        language.as_deref(),
    ));
    let _ = HUMBLE_CTX.set(Arc::new(ctx));
}

/// A rejected argument's JSON path and zod-vocabulary code: fixed literals only, never the renderer's
/// value (T-94-23).
type Rejection = (&'static str, &'static str);

/// `humbleGetGiftedAt` and `humbleGetOwnershipOverrides` take no argument.
fn parse_no_args(args: &[Value]) -> Result<(), Rejection> {
    if args.is_empty() {
        Ok(())
    } else {
        Err(("(args)", "too_big"))
    }
}

/// Runs `op` on the blocking pool. The crate's own async `dispatch` is driven with `block_on` there
/// (never `dispatch_sync`, which refuses a thread inside a runtime), so a store read stays off the
/// async workers and the op still holds its shutdown registrant.
async fn run_humble_op(
    humble: Arc<HumbleCtx>,
    op: &'static str,
    args: Vec<Value>,
    failed: &'static str,
) -> Result<Value, String> {
    tauri::async_runtime::spawn_blocking(move || {
        tauri::async_runtime::block_on(gamelib_humble::dispatch(op, &args, &humble))
    })
    .await
    .map_err(|_| failed.to_string())?
}

/// One no-argument read: validated first (so a bad call is rejected the same way before and after
/// the context is installed), then run.
async fn no_arg_read(
    channel: &'static str,
    op: &'static str,
    failed: &'static str,
    args: Vec<Value>,
) -> Result<Value, String> {
    parse_no_args(&args).map_err(|(path, code)| invalid_args(channel, &[path], &[code]))?;
    let humble = humble_ctx().ok_or_else(|| format!("{op}:not-ready"))?;
    run_humble_op(Arc::clone(humble), op, Vec::new(), failed).await
}

/// The native `humbleGetGiftedAt` handler (slice `humble`, D-16): machine name to the time the user
/// confirmed the gift action, read from the Humble store through the StoreHost.
pub(crate) fn get_gifted_at(_ctx: Arc<NativeCtx>, args: Vec<Value>) -> NativeFuture {
    Box::pin(no_arg_read(
        "humbleGetGiftedAt",
        "humble_get_gifted_at",
        "humbleGetGiftedAt: the read did not finish",
        args,
    ))
}

/// The native `humbleGetOwnershipOverrides` handler (slice `humble`, D-16): machine name to the time of
/// the "not the same game" correction.
pub(crate) fn get_ownership_overrides(_ctx: Arc<NativeCtx>, args: Vec<Value>) -> NativeFuture {
    Box::pin(no_arg_read(
        "humbleGetOwnershipOverrides",
        "humble_get_ownership_overrides",
        "humbleGetOwnershipOverrides: the read did not finish",
        args,
    ))
}

/// One `rustInvoke` call from the sidecar into a Humble op (D-24, 94-29): the three the sidecar's TypeScript
/// still needs until Phase 92 (the sign-in probe pass, the view's seed and the post-Steam-refresh recompute).
/// `dispatch_rust_channel` runs on a short-lived spawned thread, so the crate's synchronous entry point is
/// right (it refuses a thread inside a runtime). An op before [`install`] answers `<op>:not-ready`; the op
/// decodes its own arguments strictly, so this validates nothing and logs nothing.
fn rpc_humble_op(op: &'static str, args: &[Value]) -> Result<Value, String> {
    let humble = humble_ctx().ok_or_else(|| format!("{op}:not-ready"))?;
    gamelib_humble::dispatch_sync(op, args, humble)
}

/// `humble_sign_in_probe`: the boot probe pass's Humble probe. Rust reads the stored session, decides, applies
/// the verdict and answers `{ outcome, applied }`.
pub(crate) fn rpc_humble_sign_in_probe(args: &[Value]) -> Result<Value, String> {
    rpc_humble_op("humble_sign_in_probe", args)
}

/// `humble_is_logged_in`: whether a Humble user is stored, answered as a boolean (the view's seed).
pub(crate) fn rpc_humble_is_logged_in(args: &[Value]) -> Result<Value, String> {
    rpc_humble_op("humble_is_logged_in", args)
}

/// `humble_recompute_ownership`: re-derives the owned-elsewhere flags after a Steam library refresh.
pub(crate) fn rpc_humble_recompute_ownership(args: &[Value]) -> Result<Value, String> {
    rpc_humble_op("humble_recompute_ownership", args)
}

/// The handlers below are one native handler per remaining Humble renderer channel (94-28 wrote them, 94-29
/// registered them in `nativeChannels.json` and the router and deleted the TypeScript registrations in the one
/// commit, so each channel has exactly one owner).
///
/// One channel call, shared by every invoke handler: the channel's decode first (so a bad call is
/// rejected the same way before and after the context is installed, with the marker and fixed literals,
/// never the renderer's value, T-94-55), then the op on the blocking pool, holding its shutdown
/// registrant like the two 94-13 reads. `humble` is the installed context, passed in so a test drives
/// this over a real one. The channel names its op and its argument tuple in the crate's
/// `RENDERER_CHANNELS`, the one table the decode tests also read.
async fn humble_channel(
    humble: Option<Arc<HumbleCtx>>,
    channel: &'static str,
    args: Vec<Value>,
) -> Result<Value, String> {
    let spec = gamelib_humble::renderer_channel(channel)
        .ok_or_else(|| format!("{channel}:unknown-channel"))?;
    let op_args = spec
        .args
        .decode(&args)
        .map_err(|(path, code)| invalid_args(channel, &[path], &[code]))?;
    let humble = humble.ok_or_else(|| format!("{}:not-ready", spec.op))?;
    tauri::async_runtime::spawn_blocking(move || {
        tauri::async_runtime::block_on(gamelib_humble::dispatch(spec.op, &op_args, &humble))
    })
    .await
    .map_err(|_| format!("{channel}: the call did not finish"))?
}

/// One send, run on the send worker's own plain thread: the same decode, then the crate's synchronous
/// entry point (which refuses a thread inside a runtime). The op's answer is dropped, as a send has no
/// reply; an error is the fixed text the worker logs by channel only.
fn humble_send(
    humble: Option<Arc<HumbleCtx>>,
    channel: &'static str,
    args: Vec<Value>,
) -> Result<(), String> {
    let spec = gamelib_humble::renderer_channel(channel)
        .ok_or_else(|| format!("{channel}:unknown-channel"))?;
    let op_args = spec
        .args
        .decode(&args)
        .map_err(|(path, code)| invalid_args(channel, &[path], &[code]))?;
    let humble = humble.ok_or_else(|| format!("{}:not-ready", spec.op))?;
    gamelib_humble::dispatch_sync(spec.op, &op_args, &humble).map(|_| ())
}

/// Builds `pub(crate) fn <name>(ctx, args) -> NativeFuture` for each `(name, channel)` pair.
macro_rules! invoke_handlers {
    ($($(#[$doc:meta])* $name:ident => $channel:literal),+ $(,)?) => {$(
        $(#[$doc])*
        pub(crate) fn $name(_ctx: Arc<NativeCtx>, args: Vec<Value>) -> NativeFuture {
            Box::pin(humble_channel(humble_ctx().cloned(), $channel, args))
        }
    )+};
}

invoke_handlers! {
    /// `humbleGetUserInfo`: the signed-in user's display details, or `undefined` signed out.
    get_user_info => "humbleGetUserInfo",
    /// `humbleCheckHealth`: the session health probe.
    check_health => "humbleCheckHealth",
    /// `humbleSync`: the library sync, answering `{ status }`.
    sync => "humbleSync",
    /// `humbleGetKeys`: the display-safe key inventory.
    get_keys => "humbleGetKeys",
    /// `humbleGetSyncState`: the persisted sync state.
    get_sync_state => "humbleGetSyncState",
    /// `humbleMarkRedeemed`: marks a key locally redeemed (`{ gamekey, machineName }`).
    mark_redeemed => "humbleMarkRedeemed",
    /// `humbleUndoRedeemed`: reverses a local-only mark.
    undo_redeemed => "humbleUndoRedeemed",
    /// `humbleGetRevealedKeyValue`: the previously revealed key value, or `null`, by id only.
    get_revealed_key_value => "humbleGetRevealedKeyValue",
    /// `humbleGetClaimAnnotations`: the per-key reveal and redeem annotations.
    get_claim_annotations => "humbleGetClaimAnnotations",
    /// `humbleSetOwnershipOverride`: the "not the same game" correction (a bare machine name).
    set_ownership_override => "humbleSetOwnershipOverride",
    /// `humbleClearOwnershipOverride`: removes the correction.
    clear_ownership_override => "humbleClearOwnershipOverride",
    /// `humbleRecordGiftLinkOpened`: confirms the "Open Humble" gift action.
    record_gift_link_opened => "humbleRecordGiftLinkOpened",
    /// `humbleStartLogin`: opens the sign-in window and watches it.
    start_login => "humbleStartLogin",
    /// `humbleReconnect`: the sign-in window again, for an expired session.
    reconnect => "humbleReconnect",
    /// `humbleRevealKey`: the irreversible reveal of one key (`{ gamekey, machineName }`).
    reveal_key => "humbleRevealKey",
}

/// The native `humbleDisconnect` send: wipes the session and the login webview's storage. Handler shape
/// of `run_send_job` (the context, the renderer's arguments).
pub(crate) fn disconnect(_ctx: &Arc<NativeCtx>, args: Vec<Value>) -> Result<(), String> {
    humble_send(humble_ctx().cloned(), "humbleDisconnect", args)
}

/// The native `humbleStopLogin` send: the silent cancel when the sign-in route unmounts.
pub(crate) fn stop_login(_ctx: &Arc<NativeCtx>, args: Vec<Value>) -> Result<(), String> {
    humble_send(humble_ctx().cloned(), "humbleStopLogin", args)
}

#[cfg(test)]
mod tests {
    use super::*;
    use gamelib_core::shutdown::Shutdown;
    use gamelib_testutil::FakeHome;
    use serde_json::json;
    use std::sync::Mutex;

    /// Records every `(channel, args)` push.
    #[derive(Default)]
    struct RecordingEmitter(Mutex<Vec<(String, Vec<Value>)>>);

    impl FrontendEmitter for RecordingEmitter {
        fn emit(&self, channel: &str, args: Vec<Value>) {
            self.0.lock().unwrap().push((channel.to_string(), args));
        }
    }

    /// Records every line the crate wrote.
    #[derive(Default)]
    struct RecordingLog(Mutex<Vec<String>>);

    impl HumbleLog for RecordingLog {
        fn info(&self, line: &str) {
            self.0.lock().unwrap().push(format!("info {line}"));
        }
        fn warn(&self, line: &str) {
            self.0.lock().unwrap().push(format!("warn {line}"));
        }
        fn error(&self, line: &str) {
            self.0.lock().unwrap().push(format!("error {line}"));
        }
    }

    /// A host that does nothing: the humble handlers never reach the native host.
    struct NoHost;
    impl crate::native_router::NativeHost for NoHost {
        fn open_url(&self, _url: String) {}
        fn reveal_path(&self, _path: String) {}
    }

    fn router_ctx() -> Arc<NativeCtx> {
        Arc::new(NativeCtx::for_tests(Arc::new(NoHost), None))
    }

    /// A context over a fresh fake home, with the gifted-at file seeded.
    fn ctx_over(home: &FakeHome) -> Arc<HumbleCtx> {
        let dir = home.root().join("store_cache");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join("humble_gifted_at.json"),
            "{\n\t\"cactus_steam\": {\n\t\t\"giftedAt\": 1795521600000\n\t},\n\t\"__timestamp\": {\n\t\t\"cactus_steam\": \"x\"\n\t}\n}",
        )
        .unwrap();
        Arc::new(build_ctx(
            Arc::new(StoreHost::new()),
            home.root(),
            Platform::Linux,
            Arc::new(RecordingEmitter::default()),
            Arc::new(RecordingLog::default()),
            Shutdown::new(),
        ))
    }

    #[test]
    fn the_three_rpc_ops_answer_not_ready_before_install() {
        // No test installs the global context (94-29, D-24).
        assert!(humble_ctx().is_none());
        assert_eq!(
            rpc_humble_sign_in_probe(&[json!({"trigger": "boot-probe"})]),
            Err("humble_sign_in_probe:not-ready".to_string())
        );
        assert_eq!(
            rpc_humble_is_logged_in(&[]),
            Err("humble_is_logged_in:not-ready".to_string())
        );
        assert_eq!(
            rpc_humble_recompute_ownership(&[]),
            Err("humble_recompute_ownership:not-ready".to_string())
        );
    }

    #[test]
    fn the_handlers_validate_first_and_answer_not_ready_before_install() {
        // No test installs the global context.
        assert!(humble_ctx().is_none());
        let ctx = router_ctx();
        let not_ready = tauri::async_runtime::block_on(get_gifted_at(Arc::clone(&ctx), vec![]));
        assert_eq!(not_ready, Err("humble_get_gifted_at:not-ready".to_string()));
        let not_ready =
            tauri::async_runtime::block_on(get_ownership_overrides(Arc::clone(&ctx), vec![]));
        assert_eq!(
            not_ready,
            Err("humble_get_ownership_overrides:not-ready".to_string())
        );
        // A bad call is rejected with the marker and fixed literals, before the context, and the
        // renderer's value never reaches the error (T-94-23).
        for bad in [
            tauri::async_runtime::block_on(get_gifted_at(Arc::clone(&ctx), vec![json!(1)])),
            tauri::async_runtime::block_on(get_gifted_at(
                Arc::clone(&ctx),
                vec![json!("SECRET-ARG")],
            )),
            tauri::async_runtime::block_on(get_ownership_overrides(
                Arc::clone(&ctx),
                vec![json!(["x"])],
            )),
            tauri::async_runtime::block_on(get_ownership_overrides(ctx, vec![json!(null)])),
        ] {
            let error = bad.unwrap_err();
            assert!(
                error.starts_with(crate::ipc_contract::IPC_INVALID_ARGS_MARKER),
                "{error}"
            );
            assert!(!error.contains("SECRET"), "{error}");
        }
    }

    #[test]
    fn the_gifted_at_op_answers_the_seeded_file_and_the_other_is_empty() {
        let home = FakeHome::new("humble-dispatch-");
        let humble = ctx_over(&home);
        let gifted = tauri::async_runtime::block_on(run_humble_op(
            Arc::clone(&humble),
            "humble_get_gifted_at",
            Vec::new(),
            "failed",
        ));
        assert_eq!(gifted, Ok(json!({ "cactus_steam": 1795521600000_u64 })));
        let overrides = tauri::async_runtime::block_on(run_humble_op(
            humble,
            "humble_get_ownership_overrides",
            Vec::new(),
            "failed",
        ));
        assert_eq!(overrides, Ok(json!({})));
    }

    #[test]
    fn the_context_is_built_without_spawning_and_carries_the_shell_parts() {
        let home = FakeHome::new("humble-dispatch-build-");
        let emitter = Arc::new(RecordingEmitter::default());
        let log = Arc::new(RecordingLog::default());
        let ctx = build_ctx(
            Arc::new(StoreHost::new()),
            home.root(),
            Platform::Mac,
            emitter.clone(),
            log.clone(),
            Shutdown::new(),
        );
        assert_eq!(ctx.platform, Platform::Mac);
        assert_eq!(ctx.user_data, home.root());
        // Building touched neither the emitter, the log nor the disk.
        assert!(emitter.0.lock().unwrap().is_empty());
        assert!(log.0.lock().unwrap().is_empty());
        assert!(std::fs::read_dir(home.root()).unwrap().next().is_none());
    }

    /// D-94-15: the context carries the real HTTP client (no request is made by building it, a request
    /// to a closed loopback port is a transport error with no URL in it) and the host zone, which
    /// answers the offset the system applies at the instant asked.
    #[test]
    fn the_context_carries_the_http_client_and_the_host_zone() {
        let home = FakeHome::new("humble-http-zone-");
        let ctx = build_ctx(
            Arc::new(StoreHost::new()),
            home.root(),
            Platform::Linux,
            Arc::new(RecordingEmitter::default()),
            Arc::new(RecordingLog::default()),
            Shutdown::new(),
        );
        // The offset at an instant is what the log writer's lookup says, whole minutes, within a day.
        for instant in [0_i64, 1_782_864_000_000, 1_795_521_600_000] {
            let minutes = gamelib_log::SystemTz.offset_minutes(instant as u64);
            assert_eq!(ctx.local_zone().offset_east_secs_at(instant), minutes * 60);
            assert!(minutes.abs() <= 14 * 60);
        }
        // Before 1970 reads the 1970 offset; past 9999-12-01 reads the offset at that instant.
        assert_eq!(
            ctx.local_zone().offset_east_secs_at(-1_000_000_000_000),
            gamelib_log::SystemTz.offset_minutes(0) * 60
        );
        assert_eq!(
            ctx.local_zone().offset_east_secs_at(8_640_000_000_000_000),
            ctx.local_zone().offset_east_secs_at(ZONE_LOOKUP_LAST_MS)
        );
        // A request that cannot connect is an `HttpError` that names neither the URL nor its query.
        let port = {
            let probe = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
            probe.local_addr().unwrap().port()
        };
        let request = gamelib_humble::http::Request::get(
            format!("http://127.0.0.1:{port}/api/v1/order/GKSECRET?key=SECRET-KEY"),
            std::time::Duration::from_secs(5),
        );
        let error = tauri::async_runtime::block_on(ctx.http.send(request)).unwrap_err();
        let text = error.to_string();
        assert!(
            !text.contains("GKSECRET") && !text.contains("SECRET-KEY"),
            "{text}"
        );
    }

    /// Every `(title, body)` and `(channel, args)` a [`ShellHumbleUi`] was asked for.
    type UiCalls = Arc<Mutex<Vec<String>>>;

    fn recording_ui() -> (ShellHumbleUi, UiCalls) {
        let calls: UiCalls = Arc::new(Mutex::new(Vec::new()));
        let (notified, sent) = (Arc::clone(&calls), Arc::clone(&calls));
        let ui = ShellHumbleUi::with_sinks(
            Box::new(move |title, body| {
                notified
                    .lock()
                    .unwrap()
                    .push(format!("notify {title}|{body}"));
            }),
            Box::new(move |channel, args| {
                sent.lock()
                    .unwrap()
                    .push(format!("frame {channel} {}", Value::Array(args)));
            }),
        );
        (ui, calls)
    }

    #[test]
    fn the_shell_ui_passes_a_notification_and_a_sign_in_frame_to_its_sinks_unchanged() {
        let (ui, calls) = recording_ui();
        ui.notify("Humble Bundle", "A key expires soon");
        ui.send_shell_frame("humbleSignInChanged", vec![json!({ "n": 1 })]);
        assert_eq!(
            *calls.lock().unwrap(),
            [
                "notify Humble Bundle|A key expires soon",
                "frame humbleSignInChanged [{\"n\":1}]"
            ]
        );
    }

    #[test]
    fn the_context_carries_the_shell_ui_and_the_catalog() {
        let home = FakeHome::new("humble-dispatch-seams-");
        let (ui, calls) = recording_ui();
        let locales = home.root().join("locales").join("en");
        std::fs::create_dir_all(&locales).unwrap();
        std::fs::write(
            locales.join("gamelib.json"),
            "{\"humble\": {\"expiring\": \"{{title}} is expiring\"}}",
        )
        .unwrap();
        let mut ctx = build_ctx(
            Arc::new(StoreHost::new()),
            home.root(),
            Platform::Linux,
            Arc::new(RecordingEmitter::default()),
            Arc::new(RecordingLog::default()),
            Shutdown::new(),
        )
        .with_ui(Arc::new(ui));
        ctx.catalog = Some(load_catalog(&home.root().join("locales"), None));
        let catalog = ctx.catalog.as_ref().expect("the catalog was loaded");
        let params = json!({ "title": "Portal" }).as_object().cloned().unwrap();
        // A key in the bundle is rendered; one that is not falls back to its default.
        assert_eq!(
            catalog.t("gamelib:humble.expiring", "x", &params),
            "Portal is expiring"
        );
        assert_eq!(
            catalog.t("gamelib:humble.absent", "Hi {{title}}", &params),
            "Hi Portal"
        );
        let ui = ctx.ui.as_ref().expect("the ui was set");
        ui.notify("t", "b");
        assert_eq!(*calls.lock().unwrap(), ["notify t|b"]);
    }

    #[test]
    fn a_catalog_from_a_missing_folder_is_empty_and_never_fails() {
        let home = FakeHome::new("humble-dispatch-nocatalog-");
        let catalog = load_catalog(&home.root().join("no-such-locales"), Some("de"));
        let params = serde_json::Map::new();
        assert_eq!(
            catalog.t("any.key", "Default text", &params),
            "Default text"
        );
        // Loading read a folder that is not there and created nothing.
        assert!(std::fs::read_dir(home.root()).unwrap().next().is_none());
    }

    #[test]
    fn a_log_line_carries_its_level_in_the_prefix_the_shell_reads() {
        use gamelib_log::Level;
        assert_eq!(
            shell_log_level(&log_text("info", "sync started")),
            Level::Info
        );
        assert_eq!(
            shell_log_level(&log_text("warn", "sync denied")),
            Level::Warning
        );
        assert_eq!(
            shell_log_level(&log_text("error", "store unreadable")),
            Level::Error
        );
    }

    // ---- 94-28: the handlers for the remaining Humble channels (registered by 94-29) ----

    use gamelib_humble::action::split_recorded;
    use gamelib_humble::adapter::library_action::library_part_zero;
    use gamelib_humble::secrets::{HumbleSecretSource, HumbleSlot};

    /// A secret source holding one session cookie, so a sync passes its signed-in check.
    struct CookieSource;

    impl HumbleSecretSource for CookieSource {
        fn get(&self, slot: HumbleSlot) -> Result<Option<String>, String> {
            Ok(match slot {
                HumbleSlot::Session => {
                    Some("ory_session_fake=LIVE-SECRET-COOKIE-VALUE".to_string())
                }
                _ => None,
            })
        }
        fn set(&self, _slot: HumbleSlot, _value: &str) -> Result<(), String> {
            Ok(())
        }
        fn delete(&self, _slot: HumbleSlot) -> Result<(), String> {
            Ok(())
        }
        fn available(&self) -> Result<bool, String> {
            Ok(true)
        }
    }

    fn fresh_ctx(home: &FakeHome) -> HumbleCtx {
        build_ctx(
            Arc::new(StoreHost::new()),
            home.root(),
            Platform::Linux,
            Arc::new(RecordingEmitter::default()),
            Arc::new(RecordingLog::default()),
            Shutdown::new(),
        )
    }

    /// Every invoke handler with one accepted argument list for its channel.
    #[allow(clippy::type_complexity)]
    fn invoke_cases() -> Vec<(
        &'static str,
        fn(Arc<NativeCtx>, Vec<Value>) -> NativeFuture,
        Vec<Value>,
    )> {
        let key = json!({ "gamekey": "GK1", "machineName": "cactus_steam" });
        vec![
            ("humbleGetUserInfo", get_user_info, vec![]),
            ("humbleCheckHealth", check_health, vec![]),
            ("humbleSync", sync, vec![]),
            ("humbleGetKeys", get_keys, vec![]),
            ("humbleGetSyncState", get_sync_state, vec![]),
            ("humbleMarkRedeemed", mark_redeemed, vec![key.clone()]),
            ("humbleUndoRedeemed", undo_redeemed, vec![key.clone()]),
            (
                "humbleGetRevealedKeyValue",
                get_revealed_key_value,
                vec![key.clone()],
            ),
            ("humbleGetClaimAnnotations", get_claim_annotations, vec![]),
            (
                "humbleSetOwnershipOverride",
                set_ownership_override,
                vec![json!("cactus_steam")],
            ),
            (
                "humbleClearOwnershipOverride",
                clear_ownership_override,
                vec![json!("cactus_steam")],
            ),
            (
                "humbleRecordGiftLinkOpened",
                record_gift_link_opened,
                vec![json!("cactus_steam")],
            ),
            ("humbleStartLogin", start_login, vec![]),
            ("humbleReconnect", reconnect, vec![]),
            ("humbleRevealKey", reveal_key, vec![key]),
        ]
    }

    #[test]
    fn the_fifteen_invoke_handlers_decode_first_and_answer_not_ready_before_install() {
        assert!(humble_ctx().is_none());
        let ctx = router_ctx();
        let cases = invoke_cases();
        assert_eq!(cases.len(), 15);
        for (channel, handler, good) in cases {
            let spec = gamelib_humble::renderer_channel(channel).expect("a table channel");
            assert!(!spec.send, "{channel}");
            // A good call reaches the missing context.
            let answer = tauri::async_runtime::block_on(handler(Arc::clone(&ctx), good));
            assert_eq!(answer, Err(format!("{}:not-ready", spec.op)), "{channel}");
            // A bad call is rejected first, with the marker, the channel and no echo of the value.
            let bad = vec![json!("SECRET-ARG"), json!({ "gamekey": "SECRET-ARG" })];
            let error = tauri::async_runtime::block_on(handler(Arc::clone(&ctx), bad))
                .expect_err("two arguments are never valid");
            assert!(
                error.starts_with(crate::ipc_contract::IPC_INVALID_ARGS_MARKER),
                "{channel}: {error}"
            );
            assert!(error.contains(channel), "{channel}: {error}");
            assert!(!error.contains("SECRET"), "{channel}: {error}");
        }
    }

    #[test]
    fn the_two_sends_decode_first_and_answer_not_ready_before_install() {
        assert!(humble_ctx().is_none());
        let ctx = router_ctx();
        for (channel, handler) in [
            (
                "humbleDisconnect",
                disconnect as fn(&Arc<NativeCtx>, Vec<Value>) -> Result<(), String>,
            ),
            ("humbleStopLogin", stop_login),
        ] {
            let spec = gamelib_humble::renderer_channel(channel).expect("a table channel");
            assert!(spec.send, "{channel}");
            assert_eq!(
                handler(&ctx, vec![]),
                Err(format!("{}:not-ready", spec.op)),
                "{channel}"
            );
            let error = handler(&ctx, vec![json!("SECRET-ARG")]).unwrap_err();
            assert!(
                error.starts_with(crate::ipc_contract::IPC_INVALID_ARGS_MARKER),
                "{channel}: {error}"
            );
            assert!(!error.contains("SECRET"), "{channel}: {error}");
        }
    }

    #[test]
    fn an_unknown_channel_is_refused_by_name_without_running_an_op() {
        let answer = tauri::async_runtime::block_on(humble_channel(None, "humbleNoSuch", vec![]));
        assert_eq!(answer, Err("humbleNoSuch:unknown-channel".to_string()));
        assert_eq!(
            humble_send(None, "humbleGetKeys", vec![]),
            Err("humble_get_keys:not-ready".to_string()),
            "a send helper on an invoke channel still decodes and then needs the context"
        );
    }

    /// The tracer: `humbleSync` decodes its (empty) arguments and the Rust sync runs through the blocking
    /// pool over a recorded fresh library, answering the TypeScript's `{ status: 'ok' }`. The sync's
    /// library POSTs go through the action transport, not `Http`, so both halves of the recording are
    /// installed.
    #[test]
    fn the_sync_handler_runs_the_rust_sync_over_a_recorded_fresh_library() {
        let case = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("crates/gamelib-humble/tests/fixtures/recorded/library/sync-fresh-three-pages");
        let (replay, action) = split_recorded(&case).expect("the recording loads");
        // 98.5-31: the recording's later pages carry the previous page's row in part `0`; this app
        // posts the initial state on every page.
        let action = action.with_library_part_zero(&library_part_zero());
        let (replay, action) = (Arc::new(replay), Arc::new(action));
        let home = FakeHome::new("humble-dispatch-sync-");
        let mut ctx = fresh_ctx(&home);
        ctx.http = replay.clone();
        let ctx = Arc::new(
            ctx.with_action(action.clone())
                .with_secrets(Arc::new(CookieSource)),
        );

        // Arguments are validated before anything runs: a stray one never starts the sync.
        let refused = tauri::async_runtime::block_on(humble_channel(
            Some(Arc::clone(&ctx)),
            "humbleSync",
            vec![json!(1)],
        ));
        assert!(refused
            .unwrap_err()
            .starts_with(crate::ipc_contract::IPC_INVALID_ARGS_MARKER));
        assert_eq!(action.opens(), 0);

        let answer = tauri::async_runtime::block_on(humble_channel(
            Some(Arc::clone(&ctx)),
            "humbleSync",
            vec![],
        ));
        assert_eq!(answer, Ok(json!({ "status": "ok" })));
        replay.finish().expect("every recorded GET was served");
        action.finish().expect("every recorded post was served");

        // The same context answers the read channels over what the sync wrote.
        let keys = tauri::async_runtime::block_on(humble_channel(
            Some(Arc::clone(&ctx)),
            "humbleGetKeys",
            vec![],
        ))
        .expect("the keys read");
        assert!(
            keys.as_array().is_some_and(|rows| !rows.is_empty()),
            "{keys}"
        );
        let state =
            tauri::async_runtime::block_on(humble_channel(Some(ctx), "humbleGetSyncState", vec![]))
                .expect("the state read");
        assert!(state.is_object(), "{state}");
    }

    /// 98.5-29 (gap G-98.5-18): the Refresh button raises its notice from this answer, so each failing end of
    /// the sync must answer something other than `ok`. One recorded case per class, driven through the same
    /// channel; the whole answer and the sync state it leaves are asserted. `partial` has no producer in
    /// the sync (an order commits or the run is stale), so no case here claims it; the renderer treats it
    /// as a failure all the same.
    #[test]
    fn each_failing_end_of_the_sync_answers_failed_and_never_ok() {
        // (case, how many syncs the case runs before the one asserted, the sync error left behind)
        let cases: [(&str, usize, &str); 4] = [
            // A server error on a library page is a thrown fetch: the `network` class.
            (
                "sync-network-failure-keeps-the-cache-and-records-a-network-error",
                1,
                "network",
            ),
            // A denial answers failed and starts the cooldown.
            (
                "sync-denied-403-starts-the-cooldown-then-blocks-then-lapses",
                0,
                "denied",
            ),
            // An expired session commits nothing and answers failed.
            (
                "sync-session-expired-on-page-two-commits-nothing",
                0,
                "none",
            ),
            // The page's action id cannot be found: recorded as a network error.
            (
                "sync-action-id-not-found-records-a-network-error",
                0,
                "network",
            ),
        ];
        for (case, prior_syncs, sync_error) in cases {
            let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("crates/gamelib-humble/tests/fixtures/recorded/library")
                .join(case);
            let (replay, action) = split_recorded(&dir).expect("the recording loads");
            let action = action.with_library_part_zero(&library_part_zero());
            let (replay, action) = (Arc::new(replay), Arc::new(action));
            let home = FakeHome::new("humble-dispatch-sync-fail-");
            let mut ctx = fresh_ctx(&home);
            ctx.http = replay.clone();
            let ctx = Arc::new(
                ctx.with_action(action.clone())
                    .with_secrets(Arc::new(CookieSource)),
            );
            let sync_once = || {
                tauri::async_runtime::block_on(humble_channel(
                    Some(Arc::clone(&ctx)),
                    "humbleSync",
                    vec![],
                ))
            };
            for _ in 0..prior_syncs {
                assert_eq!(sync_once(), Ok(json!({ "status": "ok" })), "{case}");
            }
            assert_eq!(sync_once(), Ok(json!({ "status": "failed" })), "{case}");
            let state = tauri::async_runtime::block_on(humble_channel(
                Some(Arc::clone(&ctx)),
                "humbleGetSyncState",
                vec![],
            ))
            .expect("the state read");
            assert_eq!(state["syncError"], json!(sync_error), "{case}: {state}");
        }
    }

    /// 98.5-31 (gap G-98.5-17): a library page after the first that still answers 500 ends the refresh as
    /// `failed`, with no key committed, as 98.5-29's table gives for every failing end. Page 1 answers a
    /// page and page 2 the 93-byte 500 the live site gave to the previous state echoed back. Both posts
    /// carry the initial state in part `0`, the request that 98.5-31 made for the page 2 failure
    /// (`98.5-HUMBLE-EVIDENCE-2.md`, class `state`): the answer stays `failed` when page 2 still fails.
    #[test]
    fn a_library_page_two_that_answers_500_leaves_the_refresh_failed_and_the_list_empty() {
        use gamelib_humble::action::{
            ActionBody, ActionError, ActionFuture, ActionOpened, ActionPost, ActionReply,
            ActionReplyKind, HumbleActionTransport,
        };
        use gamelib_humble::adapter::action_ids::{ActionIdEntry, ServerAction};
        use std::sync::Mutex;

        struct PageTwoFails {
            posts: Mutex<Vec<(String, String)>>,
        }
        impl HumbleActionTransport for PageTwoFails {
            fn open(&self, _page_url: String) -> ActionFuture<'_, ActionOpened> {
                Box::pin(async {
                    Ok(ActionOpened {
                        session_id: "page-two-fails".to_string(),
                    })
                })
            }
            fn post(&self, post: ActionPost) -> ActionFuture<'_, ActionReply> {
                let ActionBody::Multipart(parts) = &post.body else {
                    return Box::pin(async { Err(ActionError::FetchFailed) });
                };
                let part = |name: &str| {
                    parts
                        .iter()
                        .find(|(n, _)| n == name)
                        .map(|(_, v)| v.clone())
                        .unwrap_or_default()
                };
                let page = part("_1_page");
                self.posts.lock().unwrap().push((page.clone(), part("0")));
                Box::pin(async move {
                    let (status, body) = if page == "1" {
                        (
                            200,
                            "1:{\"results\":[{\"id\":\"made-up-1\"}],\"pagination\":{\"page\":1,\"totalPages\":2,\"totalDocs\":6},\"success\":true,\"requestId\":\"1\"}\n".to_string(),
                        )
                    } else {
                        (500, "x".repeat(93))
                    };
                    Ok(ActionReply {
                        status,
                        body,
                        content_type: Some("text/x-component".to_string()),
                        redirected: false,
                        kind: ActionReplyKind::Basic,
                    })
                })
            }
            fn close(&self, _session_id: &str) -> bool {
                true
            }
        }

        let transport = Arc::new(PageTwoFails {
            posts: Mutex::new(Vec::new()),
        });
        let home = FakeHome::new("humble-dispatch-sync-page-two-");
        let ctx = fresh_ctx(&home);
        ctx.action_ids.set(
            ServerAction::Library,
            Some(ActionIdEntry {
                id: "a".repeat(42),
                chunk: "/_next/static/chunks/bbb.js".to_string(),
            }),
        );
        let ctx = Arc::new(
            ctx.with_action(transport.clone())
                .with_secrets(Arc::new(CookieSource)),
        );
        let answer = tauri::async_runtime::block_on(humble_channel(
            Some(Arc::clone(&ctx)),
            "humbleSync",
            vec![],
        ));
        assert_eq!(answer, Ok(json!({ "status": "failed" })));
        let posts = transport.posts.lock().unwrap().clone();
        assert_eq!(
            posts,
            [
                ("1".to_string(), library_part_zero()),
                ("2".to_string(), library_part_zero()),
            ]
        );
        let keys = tauri::async_runtime::block_on(humble_channel(
            Some(Arc::clone(&ctx)),
            "humbleGetKeys",
            vec![],
        ))
        .expect("the keys read");
        assert_eq!(keys, json!([]), "no partial library was committed");
    }

    /// 98.5-35 (gap G-98.5-18): the transport the hidden Humble page opens through, a counting fake that
    /// would serve a one-page library, behind the offline gate with a scripted check. With the check saying
    /// offline the sync answers `failed` at once, the fake is never opened, and the log names the class.
    #[test]
    fn a_refresh_with_the_network_off_fails_at_once_and_never_opens_the_page() {
        use crate::humble_action_transport::OfflineGate;
        use gamelib_humble::action::{
            ActionBody, ActionError, ActionFuture, ActionOpened, ActionPost, ActionReply,
            ActionReplyKind, HumbleActionTransport,
        };
        use gamelib_humble::adapter::action_ids::{ActionIdEntry, ServerAction};
        use std::sync::atomic::{AtomicUsize, Ordering};

        #[derive(Default)]
        struct Counting {
            opens: AtomicUsize,
            posts: AtomicUsize,
            closes: AtomicUsize,
        }
        impl HumbleActionTransport for Counting {
            fn open(&self, _page_url: String) -> ActionFuture<'_, ActionOpened> {
                self.opens.fetch_add(1, Ordering::SeqCst);
                Box::pin(async {
                    Ok(ActionOpened {
                        session_id: "counting".to_string(),
                    })
                })
            }
            fn post(&self, post: ActionPost) -> ActionFuture<'_, ActionReply> {
                self.posts.fetch_add(1, Ordering::SeqCst);
                let page = match &post.body {
                    ActionBody::Multipart(parts) => parts
                        .iter()
                        .find(|(n, _)| n == "_1_page")
                        .map(|(_, v)| v.clone())
                        .unwrap_or_default(),
                    ActionBody::Text(_) => String::new(),
                };
                Box::pin(async move {
                    if page.is_empty() {
                        return Err(ActionError::FetchFailed);
                    }
                    Ok(ActionReply {
                        status: 200,
                        body: "1:{\"results\":[],\"pagination\":{\"page\":1,\"totalPages\":1,\"totalDocs\":0},\"success\":true,\"requestId\":\"1\"}\n".to_string(),
                        content_type: Some("text/x-component".to_string()),
                        redirected: false,
                        kind: ActionReplyKind::Basic,
                    })
                })
            }
            fn close(&self, _session_id: &str) -> bool {
                self.closes.fetch_add(1, Ordering::SeqCst);
                true
            }
        }

        // A context over a fresh home whose transport is the gate around `inner` and whose log is kept.
        let build = |offline: bool, inner: &Arc<Counting>, asked: &Arc<AtomicUsize>| {
            let home = FakeHome::new("humble-dispatch-offline-");
            let log = Arc::new(RecordingLog::default());
            let ctx = build_ctx(
                Arc::new(StoreHost::new()),
                home.root(),
                Platform::Linux,
                Arc::new(RecordingEmitter::default()),
                log.clone(),
                Shutdown::new(),
            );
            ctx.action_ids.set(
                ServerAction::Library,
                Some(ActionIdEntry {
                    id: "a".repeat(42),
                    chunk: "/_next/static/chunks/bbb.js".to_string(),
                }),
            );
            let asked = Arc::clone(asked);
            let gate = OfflineGate::new(
                inner.clone(),
                Arc::new(move || {
                    asked.fetch_add(1, Ordering::SeqCst);
                    Box::pin(async move { offline })
                        as crate::humble_action_transport::OfflineFuture
                }),
            );
            let ctx = Arc::new(
                ctx.with_action(Arc::new(gate))
                    .with_secrets(Arc::new(CookieSource)),
            );
            (home, log, ctx)
        };
        let sync = |ctx: &Arc<HumbleCtx>| {
            tauri::async_runtime::block_on(humble_channel(
                Some(Arc::clone(ctx)),
                "humbleSync",
                vec![],
            ))
        };

        // Offline: failed, class `network`, the fake never opened, the cause named in the log.
        let inner = Arc::new(Counting::default());
        let asked = Arc::new(AtomicUsize::new(0));
        let (_home, log, ctx) = build(true, &inner, &asked);
        assert_eq!(sync(&ctx), Ok(json!({ "status": "failed" })));
        let state = tauri::async_runtime::block_on(humble_channel(
            Some(Arc::clone(&ctx)),
            "humbleGetSyncState",
            vec![],
        ))
        .expect("the state read");
        assert_eq!(state["syncError"], json!("network"), "{state}");
        assert_eq!(inner.opens.load(Ordering::SeqCst), 0, "no page was opened");
        assert_eq!(inner.posts.load(Ordering::SeqCst), 0);
        assert_eq!(asked.load(Ordering::SeqCst), 1, "one check per open");
        let lines = log.0.lock().unwrap().clone();
        assert!(
            lines.iter().any(|l| l.contains(
                "Humble sync: library fetch threw (transient), cache untouched: action failed: offline"
            )),
            "{lines:?}"
        );

        // Online: the fake is opened as it was without the gate.
        let inner = Arc::new(Counting::default());
        let asked = Arc::new(AtomicUsize::new(0));
        let (_home, _log, ctx) = build(false, &inner, &asked);
        assert_eq!(sync(&ctx), Ok(json!({ "status": "ok" })));
        assert_eq!(inner.opens.load(Ordering::SeqCst), 1);
        assert_eq!(asked.load(Ordering::SeqCst), 1);
    }

    /// 98.5-39 (gap G-98.5-18): the page that hung in 98.5-RECHECK3-UAT #1, end to end through the dispatched
    /// refresh over the recorded three page library. One page whose post never answers once: the refresh
    /// still finishes with the full list and no failure. One whose post never answers twice: the answer
    /// is `failed`, the class is `network` (the banner), and nothing partial is committed. The waits are
    /// real here (the dispatch runs on the shell's runtime), so both runs go side by side.
    #[test]
    fn a_hung_library_page_is_retried_and_a_page_that_hangs_twice_fails_as_a_network_error() {
        let case = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("crates/gamelib-humble/tests/fixtures/recorded/library/sync-fresh-three-pages");
        let run = |hangs: usize| {
            let (replay, action) = split_recorded(&case).expect("the recording loads");
            let action = action.with_library_part_zero(&library_part_zero());
            action.script_hang(2, hangs);
            let (replay, action) = (Arc::new(replay), Arc::new(action));
            let home = FakeHome::new("humble-dispatch-hang-");
            let log = Arc::new(RecordingLog::default());
            let mut ctx = build_ctx(
                Arc::new(StoreHost::new()),
                home.root(),
                Platform::Linux,
                Arc::new(RecordingEmitter::default()),
                log.clone(),
                Shutdown::new(),
            );
            ctx.http = replay.clone();
            let ctx = Arc::new(
                ctx.with_action(action.clone())
                    .with_secrets(Arc::new(CookieSource)),
            );
            let answer = tauri::async_runtime::block_on(humble_channel(
                Some(Arc::clone(&ctx)),
                "humbleSync",
                vec![],
            ));
            let keys = tauri::async_runtime::block_on(humble_channel(
                Some(Arc::clone(&ctx)),
                "humbleGetKeys",
                vec![],
            ))
            .expect("the keys read");
            let state = tauri::async_runtime::block_on(humble_channel(
                Some(ctx),
                "humbleGetSyncState",
                vec![],
            ))
            .expect("the state read");
            (answer, keys, state, action, log, home)
        };
        let (once, twice) = std::thread::scope(|scope| {
            let once = scope.spawn(|| run(1));
            let twice = scope.spawn(|| run(2));
            (
                once.join().expect("run once"),
                twice.join().expect("run twice"),
            )
        });

        let (answer, keys, _state, action, log, _home) = once;
        assert_eq!(answer, Ok(json!({ "status": "ok" })));
        assert!(
            keys.as_array().is_some_and(|rows| !rows.is_empty()),
            "{keys}"
        );
        action
            .finish()
            .expect("every recorded post was served once the hung one was repeated");
        assert_eq!(
            action.opens(),
            2,
            "a fresh page was opened for the hung one"
        );
        let lines = log.0.lock().unwrap().clone();
        assert!(
            lines
                .iter()
                .any(|l| l.contains("asking again in a fresh page")),
            "{lines:?}"
        );

        let (answer, keys, state, action, _log, _home) = twice;
        assert_eq!(answer, Ok(json!({ "status": "failed" })));
        assert_eq!(state["syncError"], json!("network"), "{state}");
        assert_eq!(keys, json!([]), "no partial library was committed");
        assert_eq!(action.opens(), action.closes(), "opens equal closes");
    }

    #[test]
    fn the_machine_name_and_key_channels_run_their_ops_over_a_fake_home() {
        let home = FakeHome::new("humble-dispatch-ops-");
        let ctx = Arc::new(fresh_ctx(&home));
        let run = |channel: &'static str, args: Vec<Value>| {
            tauri::async_runtime::block_on(humble_channel(Some(Arc::clone(&ctx)), channel, args))
        };
        // The bare machine name is wrapped for the op (the op re-validates it against the library, so an
        // unknown name writes nothing and still answers `null`).
        assert_eq!(
            run("humbleSetOwnershipOverride", vec![json!("cactus_steam")]),
            Ok(Value::Null)
        );
        assert_eq!(
            run("humbleClearOwnershipOverride", vec![json!("cactus_steam")]),
            Ok(Value::Null)
        );
        // An unknown key reveals nothing, and a sign-in watch that never started stops quietly.
        assert_eq!(
            run(
                "humbleGetRevealedKeyValue",
                vec![json!({ "gamekey": "GK-none", "machineName": "none" })]
            ),
            Ok(Value::Null)
        );
        assert_eq!(
            humble_send(Some(Arc::clone(&ctx)), "humbleStopLogin", vec![]),
            Ok(())
        );
    }
}
