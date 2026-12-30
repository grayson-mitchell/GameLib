//! Handlers for the `steampoll_*` ops the shell calls in process (Phase 80 plan 18, Phase 81 plan 02). Each validates
//! through its Args struct then calls the Tauri-free `gamelib-steampoll` dispatch on the calling
//! worker thread (the four async ops block on the crate's own runtime and answer `wrong-thread` if
//! called from inside one). Nothing here formats an argument, path or title into a log line (T-28-04).

use super::*;
use gamelib_i18n::Catalog;
use gamelib_steamlib::dispatch::facade as steamlib_facade;
use gamelib_steamlib::owner::Owner;
use gamelib_steampoll::host::{Notification, NotifyText, PollHost, StateSink};
use gamelib_steampoll::profile::SidecarProfile;
use serde::Deserialize;
use std::path::{Path, PathBuf};

pub(crate) fn rpc_steampoll_acf_read_update(args: &[Value]) -> Result<Value, String> {
    SteampollAcfReadUpdateArgs::from_args(args)?;
    gamelib_steampoll::dispatch("steampoll_acf_read_update", args)
}

pub(crate) fn rpc_steampoll_read_running_app_id(args: &[Value]) -> Result<Value, String> {
    SteampollReadRunningAppIdArgs::from_args(args)?;
    gamelib_steampoll::dispatch("steampoll_read_running_app_id", args)
}

pub(crate) fn rpc_steampoll_status(args: &[Value]) -> Result<Value, String> {
    SteampollStatusArgs::from_args(args)?;
    gamelib_steampoll::dispatch("steampoll_status", args)
}

/// Boot work: start the running poll (D-11: nothing re-arms a persisted restart hold at boot).
/// Returns at once (T-80-65).
pub(crate) fn steampoll_boot() {
    let Some(facade) = gamelib_steampoll::dispatch::facade::current() else {
        shell_eprintln!("[shell] steampoll boot skipped: no facade");
        return;
    };
    // The running poll starts at boot (first probe after 5 s).
    facade.running.start();
    // And the watch of the updates Steam runs by itself (first check after 5 s).
    facade.client_updates.start();
}

/// `RunEvent::Exit`: cancel every poll and kill every monitor child, within `bound` (D-07, D-12).
/// Returns `true` when polls were still running at `bound`; the caller names that overrun.
pub(crate) fn steampoll_exit_shutdown(bound: Duration) -> bool {
    let Some(facade) = gamelib_steampoll::dispatch::facade::current() else {
        return false;
    };
    let registry = facade.registry.clone();
    let still = gamelib_steampoll::runtime::handle().block_on(registry.cancel_all_and_wait(bound));
    facade.polls.stop_all_monitors();
    // The registry cancel ends the watch; this covers a check that overran the bound.
    facade.client_updates.stop_monitors();
    still > 0
}

/// The Node `process.arch` spelling `appPaths.ts` puts in `public/bin/<arch>/...`.
fn node_arch() -> &'static str {
    if cfg!(target_arch = "aarch64") {
        "arm64"
    } else if cfg!(target_arch = "x86_64") {
        "x64"
    } else {
        std::env::consts::ARCH
    }
}

/// `appPaths.ts` `darwinBin('steam-bridge-helper')`: `<app root>/<asset dir>/bin/<arch>/darwin/...`.
/// `None` off macOS.
fn bridge_helper_path_for(
    app_root: &Path,
    asset_dir: &str,
    arch: &str,
    macos: bool,
) -> Option<PathBuf> {
    macos.then(|| {
        app_root
            .join(asset_dir)
            .join("bin")
            .join(arch)
            .join("darwin")
            .join("steam-bridge-helper")
    })
}

/// The app root and asset dir the sidecar's `appPaths.ts` uses (`public` in dev, `build` packaged).
pub(crate) fn app_root_and_asset_dir(app: &AppHandle) -> (PathBuf, &'static str) {
    if cfg!(debug_assertions) {
        (PathBuf::from(resolve_dev_app_root()), "public")
    } else {
        (PathBuf::from(resolve_packaged_app_root(app)), "build")
    }
}

/// The shipped locales in the profile's language, read at each lookup: the engine's notices and dialogs and the download
/// queue's notices.
pub(crate) fn profile_catalog(app: &AppHandle) -> gamelib_i18n::LiveCatalog {
    let (app_root, asset_dir) = app_root_and_asset_dir(app);
    gamelib_i18n::LiveCatalog::following(app_root.join(asset_dir).join("locales"), || {
        gamelib_steampoll::profile::SidecarProfile::current().and_then(|profile| profile.language())
    })
}

/// The bundled `steam-bridge-helper` this shell ships. `None` off macOS.
pub(crate) fn bundled_bridge_helper_path(app: &AppHandle) -> Option<PathBuf> {
    let (app_root, asset_dir) = app_root_and_asset_dir(app);
    bridge_helper_path_for(&app_root, asset_dir, node_arch(), cfg!(target_os = "macos"))
}

/// Renders `n` through the catalog for the user's language and shows it, on a thread of its own: a slow
/// OS call must never block a poll (or an owner op). The poll host and the Steam library owner's host
/// both notify through this one function, so the two render alike.
pub(crate) fn show_translated_notification(
    app: &AppHandle,
    profile: &SidecarProfile,
    locales_dir: &std::path::Path,
    n: Notification,
) {
    let app = app.clone();
    let language = profile.language().unwrap_or_else(|| "en".to_string());
    let locales = locales_dir.to_path_buf();
    std::thread::spawn(move || {
        let catalog = Catalog::load(&locales, &language);
        let title = render_notify_text(&catalog, &n.title);
        let body = render_notify_text(&catalog, &n.body);
        if let Err(e) = show_notification(&app, Some(&title), Some(&body)) {
            shell_eprintln!("[shell] steampoll notify failed: {e}");
        }
    });
}

/// Renders a notification text through the catalog (`Literal` passes through). An OS notification shows text
/// as given, so params are placed as written (`t_unescaped`; quick 261204-bjt), the same rule as gamelib-engine's
/// notices (quick 261204-7je).
fn render_notify_text(catalog: &Catalog, text: &NotifyText) -> String {
    match text {
        NotifyText::Literal(s) => s.clone(),
        NotifyText::Key {
            key,
            default,
            params,
        } => catalog.t_unescaped(key, default, params),
    }
}

/// The one place in the shell that builds the `FRONTEND_MESSAGE_EVENT` payload for a push that
/// originates in Rust.
pub(crate) struct TauriFrontendEmitter(pub(crate) AppHandle);

impl gamelib_core::emitter::FrontendEmitter for TauriFrontendEmitter {
    fn emit(&self, channel: &str, args: Vec<Value>) {
        // Every status of a Steam game passes here, whoever sends it.
        crate::steamlaunch_dispatch::note_game_status(channel, &args);
        // Same payload the sidecar relay emits, so the frontend is unchanged (D-04).
        let app = self.0.clone();
        let payload = FrontendMessagePayload {
            channel: channel.to_string(),
            args,
        };
        // A dialog raised before the renderer listens is held until it does (98.4 WR-02).
        crate::frontend_ready_native::global().deliver(
            channel,
            Box::new(move || {
                let _ = app.emit(FRONTEND_MESSAGE_EVENT, payload);
            }),
        );
    }
}

/// The production poll host. Logs only channel names and appIds (T-80-62).
pub(crate) struct ShellPollHost {
    app: AppHandle,
    emitter: TauriFrontendEmitter,
    profile: SidecarProfile,
    locales_dir: PathBuf,
    helper: Option<PathBuf>,
}

impl PollHost for ShellPollHost {
    fn emit_frontend(&self, channel: &str, args: Vec<Value>) {
        gamelib_core::emitter::FrontendEmitter::emit(&self.emitter, channel, args);
    }

    fn notify(&self, n: Notification) {
        show_translated_notification(&self.app, &self.profile, &self.locales_dir, n);
    }

    fn bridge_helper_path(&self) -> Option<PathBuf> {
        self.helper.clone()
    }

    fn shell_pid(&self) -> u32 {
        std::process::id()
    }

    fn uninstall_ended(&self, app_id: &str, gone: bool) {
        crate::uninstall_native::steam_uninstall_ended(app_id, gone);
    }
}

/// Installs the poll facade over `host`, with `owner` as the sink every poll applies its state events
/// through (D-08). With no owner the facade is not installed and one line says so: a poll never runs
/// without an applier, and nothing falls back to the TS handler (D-16, D-19). Answers whether the facade
/// was installed.
fn install_polls_over(
    host: Arc<dyn PollHost>,
    profile: SidecarProfile,
    owner: Option<Owner>,
) -> bool {
    let Some(owner) = owner else {
        shell_eprintln!(
            "[shell] steampoll host not installed: no library owner to apply poll results"
        );
        return false;
    };
    let sink: Arc<dyn StateSink> = Arc::new(owner);
    gamelib_steampoll::dispatch::facade::install(
        host,
        Arc::new(gamelib_proc::runner::ProcRunner::helper("steampoll")),
        Arc::new(gamelib_steampoll::runtime::SystemClock),
        profile,
        sink,
    )
}

/// Builds the real host and installs the poll facade over the library owner `install_steamlib_owner`
/// installed. Call after it and before the sidecar is spawned.
pub(crate) fn install_steampoll_host(app: &AppHandle) {
    let Some(mut profile) = SidecarProfile::current() else {
        shell_eprintln!("[shell] steampoll host not installed: no home directory");
        return;
    };
    let (app_root, asset_dir) = app_root_and_asset_dir(app);
    let locales_dir = app_root.join(asset_dir).join("locales");
    profile.locales_dir = Some(locales_dir.clone());
    let helper = bundled_bridge_helper_path(app);
    let host = Arc::new(ShellPollHost {
        app: app.clone(),
        emitter: TauriFrontendEmitter(app.clone()),
        profile: profile.clone(),
        locales_dir,
        helper,
    });
    install_polls_over(host, profile, steamlib_facade::current());
}

// Argument decoders moved here from the generated contract, unchanged (98.5-10): the `rustInvoke` wire that
// shared them is gone and this handler still calls the same op in process.

#[allow(dead_code)] // the decode validates every member; the caller reads only what it needs
#[derive(Debug, Clone, Deserialize)]
pub(crate) struct SteampollAcfReadUpdateArgs {
    pub(crate) roots: SteampollAcfReadUpdateArgsRoots,
    #[serde(rename = "appId")]
    pub(crate) app_id: String,
    pub(crate) source: SteampollAcfReadUpdateArgsSource,
}

#[allow(dead_code)] // the decode validates every member; the caller reads only what it needs
#[derive(Debug, Clone, Deserialize)]
pub(crate) struct SteampollAcfReadUpdateArgsRoots {
    #[serde(rename = "steamRoot")]
    pub(crate) steam_root: String,
    #[serde(rename = "bottleSteamappsRoot")]
    #[serde(default)]
    pub(crate) bottle_steamapps_root: Option<String>,
    #[serde(rename = "bridgeSteamappsRoot")]
    #[serde(default)]
    pub(crate) bridge_steamapps_root: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
pub(crate) enum SteampollAcfReadUpdateArgsSource {
    #[serde(rename = "native")]
    Native,
    #[serde(rename = "bottle")]
    Bottle,
    #[serde(rename = "bridge")]
    Bridge,
}

impl SteampollAcfReadUpdateArgs {
    pub(crate) fn from_args(args: &[Value]) -> Result<Self, String> {
        let first = args
            .first()
            .ok_or_else(|| "steampoll_acf_read_update:bad-args".to_string())?;
        serde_json::from_value(first.clone())
            .map_err(|_| "steampoll_acf_read_update:bad-args".to_string())
    }
}

#[allow(dead_code)] // the decode validates every member; the caller reads only what it needs
#[derive(Debug, Clone, Deserialize)]
pub(crate) struct SteampollReadRunningAppIdArgs {
    #[serde(default)]
    pub(crate) strict: Option<bool>,
}

impl SteampollReadRunningAppIdArgs {
    pub(crate) fn from_args(args: &[Value]) -> Result<Self, String> {
        let first = args
            .first()
            .filter(|v| !v.is_null())
            .cloned()
            .unwrap_or_else(|| Value::Object(serde_json::Map::new()));
        serde_json::from_value(first)
            .map_err(|_| "steampoll_read_running_app_id:bad-args".to_string())
    }
}

#[derive(Debug, Clone, Copy)]
pub(crate) struct SteampollStatusArgs;

impl SteampollStatusArgs {
    pub(crate) fn from_args(_args: &[Value]) -> Result<Self, String> {
        Ok(Self)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gamelib_core::shutdown::Shutdown;
    use gamelib_steamlib::owner::{KnownFixReport, OwnerHost};
    use gamelib_steamlib::session::NativeOp;
    use gamelib_steampoll::client_updates::CLIENT_UPDATES_POLL_KEY;
    use gamelib_steampoll::dispatch::facade;
    use gamelib_steampoll::registry::PollKind;
    use serde_json::json;

    /// The poll facade is process-wide: tests that touch it take turns, and each starts without one.
    static FACADE: Mutex<()> = Mutex::new(());

    fn facade_turn() -> std::sync::MutexGuard<'static, ()> {
        let turn = FACADE.lock().unwrap_or_else(|e| e.into_inner());
        facade::reset_for_test();
        turn
    }

    struct QuietPollHost;

    impl PollHost for QuietPollHost {
        fn emit_frontend(&self, _channel: &str, _args: Vec<Value>) {}
        fn notify(&self, _n: Notification) {}
        fn bridge_helper_path(&self) -> Option<PathBuf> {
            None
        }
        fn shell_pid(&self) -> u32 {
            0
        }
    }

    struct QuietOwnerHost;

    impl OwnerHost for QuietOwnerHost {
        fn emit_frontend(&self, _channel: &str, _args: Vec<Value>) {}
        fn notify(&self, _n: Notification) {}
        fn send_frame(&self, _channel: &str, _args: Vec<Value>) {}
        fn report_known_fix(&self, _report: KnownFixReport) {}
        fn log(&self, _line: &str) {}
    }

    fn quiet_owner() -> Owner {
        Owner::open_read_only(
            Arc::new(gamelib_core::clock::SystemClock),
            Arc::new(QuietOwnerHost),
            gamelib_steampoll::runtime::handle(),
            Shutdown::new(),
        )
        .expect("a read-only owner")
    }

    fn profile() -> SidecarProfile {
        SidecarProfile::resolve(
            gamelib_steampoll::profile::Platform::current(),
            "/fake",
            &|_| None,
        )
    }

    /// T-89-39: with no owner there is no applier, so the poll facade is not installed (and so no poll
    /// can run, and none falls back to the TS handler).
    #[test]
    fn no_owner_means_no_poll_facade() {
        let _turn = facade_turn();
        assert!(!install_polls_over(
            Arc::new(QuietPollHost),
            profile(),
            None
        ));
        assert!(facade::current().is_none());
        // The steampoll channels then answer `not-configured`: nothing runs a poll.
        assert_eq!(
            gamelib_steampoll::dispatch("steampoll_install_stop", &[json!({"appId": "1"})]),
            Err("steampoll:not-configured".to_string())
        );
    }

    /// The owner the shell installed is the one the polls apply through: the facade's sink answers from it.
    #[test]
    fn the_installed_owner_is_the_polls_sink() {
        let _turn = facade_turn();
        let owner = quiet_owner();
        assert!(install_polls_over(
            Arc::new(QuietPollHost),
            profile(),
            Some(owner.clone())
        ));
        let sink = facade::current().expect("facade installed").sink.clone();
        assert!(!sink.native_in_flight("1"));
        owner.session_native("1", 1, NativeOp::Begin);
        assert!(sink.native_in_flight("1"));
        facade::reset_for_test();
    }

    #[test]
    fn boot_and_hooks_are_inert_without_a_facade() {
        let _turn = facade_turn();
        let start = std::time::Instant::now();
        steampoll_boot();
        let bound = Duration::from_millis(3_500);
        assert!(!steampoll_exit_shutdown(bound));
        assert!(start.elapsed() < bound);
    }

    #[test]
    fn boot_starts_the_watch_of_steams_updates_and_exit_ends_it() {
        let _turn = facade_turn();
        assert!(install_polls_over(
            Arc::new(QuietPollHost),
            profile(),
            Some(quiet_owner())
        ));
        let registry = facade::current()
            .expect("facade installed")
            .registry
            .clone();
        steampoll_boot();
        assert!(registry.is_active(PollKind::ClientUpdates, CLIENT_UPDATES_POLL_KEY));
        assert!(!steampoll_exit_shutdown(Duration::from_millis(3_500)));
        assert!(!registry.is_active(PollKind::ClientUpdates, CLIENT_UPDATES_POLL_KEY));
        facade::reset_for_test();
    }

    #[test]
    fn frontend_payload_matches_the_relay_shape() {
        let p = FrontendMessagePayload {
            channel: "gameStatusUpdate".into(),
            args: vec![json!({"appName": "1"})],
        };
        assert_eq!(
            serde_json::to_value(&p).unwrap(),
            json!({"channel": "gameStatusUpdate", "args": [{"appName": "1"}]})
        );
    }

    #[test]
    fn helper_path_follows_app_paths_ts() {
        let root = Path::new("/app");
        assert_eq!(
            bridge_helper_path_for(root, "public", "arm64", true),
            Some(PathBuf::from(
                "/app/public/bin/arm64/darwin/steam-bridge-helper"
            ))
        );
        assert_eq!(bridge_helper_path_for(root, "build", "x64", false), None);
    }

    #[test]
    fn notify_text_literal_passes_through_and_key_falls_back_to_default() {
        let dir = std::env::temp_dir().join("gamelib-steampoll-no-locales");
        let c = Catalog::load(&dir, "en");
        assert_eq!(
            render_notify_text(&c, &NotifyText::Literal("hi".into())),
            "hi"
        );
        let k = NotifyText::Key {
            key: "no.such.key".into(),
            default: "Hello {{name}}".into(),
            params: serde_json::Map::new(),
        };
        assert!(render_notify_text(&c, &k).starts_with("Hello"));
    }

    #[test]
    fn a_poll_notification_shows_a_title_with_an_apostrophe_and_a_slash_as_written() {
        // An OS notification shows text as given, so a param is placed as written (quick 261204-bjt).
        let dir = std::env::temp_dir().join("gamelib-steampoll-no-locales");
        let c = Catalog::load(&dir, "en");
        let title = "Baldur's Gate 3 / Director's Cut";
        let mut params = serde_json::Map::new();
        params.insert("game".into(), json!(title));
        let k = NotifyText::Key {
            key: "steam.waitingForSteam.notify".into(),
            default: "Restart Steam to finish installing {{game}}".into(),
            params,
        };
        assert_eq!(
            render_notify_text(&c, &k),
            "Restart Steam to finish installing Baldur's Gate 3 / Director's Cut"
        );
        assert_eq!(
            render_notify_text(&c, &NotifyText::Literal(title.into())),
            title
        );
    }

    #[test]
    fn read_running_app_id_accepts_an_absent_object_like_the_zod_schema() {
        // `[]` and `[null]` (`[undefined]` over JSON) are valid sends (80-REVIEW B/WR-03).
        assert_eq!(
            SteampollReadRunningAppIdArgs::from_args(&[])
                .unwrap()
                .strict,
            None
        );
        assert_eq!(
            SteampollReadRunningAppIdArgs::from_args(&[Value::Null])
                .unwrap()
                .strict,
            None
        );
        assert_eq!(
            SteampollReadRunningAppIdArgs::from_args(&[json!({"strict": true})])
                .unwrap()
                .strict,
            Some(true)
        );
        assert_eq!(
            SteampollReadRunningAppIdArgs::from_args(&[json!("x")]).unwrap_err(),
            "steampoll_read_running_app_id:bad-args"
        );
    }
}
