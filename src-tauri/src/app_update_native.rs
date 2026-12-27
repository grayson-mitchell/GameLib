//! GameLib's own update at launch (99-06, D-09), in Rust only: the gate, the one check, the box and the shell's
//! [`AppUpdatePorts`] behind `gamelib_app::app_update::run_offer`. The renderer gets no updater permission and no channel.
//! The GAME update check is [`crate::updates_native`].
//!
//! One start: [`start`] (in `run_setup`) reads the facts and holds the check, making no request. The first `frontendReady`
//! releases it ([`on_frontend_ready`]), [`UPDATE_CHECK_DELAY`] later it waits for the network, asks the feed once, and offers
//! a newer version in one box. After a yes, a system notification says that the download has begun. A start by a `gamelib://` link makes no request: an argument is read with the facts, and the
//! link macOS delivers as an event later is read at check time ([`crate::links_native::start_link`]).
//!
//! The delay is past the download queue's own startup wait, so the box never stands in front of
//! an unloaded window and a stored download is running again when the person answers. One `updater:` line says what
//! happened; the feed's release notes are neither shown nor logged, and the plugin's error text goes to stderr only.
//!
//! On Windows the install ends the process inside the plugin, so its hook runs the shell's one exit work
//! (`exit_work_before_installer`), which runs once however the exit comes.
//!
//! Signatures: the feed and the public key are `tauri.conf.json`'s. The plugin verifies the package before it returns the
//! bytes, and nothing here overrides the key, the feed or the version comparison.
//!
//! Shutdown contract. The delay after `frontendReady` is one task on the shell's runtime holding the `app-update-delay`
//! registrant for at most [`UPDATE_CHECK_DELAY`], ended by the token. The wait for the network is
//! `run_once_when_online`'s, bounded by [`ONLINE_WAIT_BOUND`], under `app-update-check`, which its thread keeps for the check
//! itself: one request, at most [`CHECK_TIMEOUT`], dropped by the token. A found offer goes to a thread named `app-update`
//! that holds NO registrant while a box is open, so a person who has not answered never holds an exit open. It holds
//! `app-update` while the package downloads, ended after [`DOWNLOAD_IDLE`] with nothing arriving or after
//! [`DOWNLOAD_CEILING`] in all, and dropped by the token; the bytes live in
//! memory, so an exit then leaves the installed version as it was. It holds `app-update` again while the install replaces
//! the app on macOS and Linux, so an exit waits for that within its one budget; on Windows it holds nothing there, as the
//! exit work runs inside the install. Neither covers a kill, or an exit that skips the shell's exit work. No process or
//! timer outlives these.

use super::*;

use std::future::Future;
use std::path::{Path, PathBuf};
use std::pin::Pin;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;

use gamelib_app::app_update::{
    offer_from, run_offer, skip_reason, AppUpdatePorts, DownloadNotice, FailurePrompt, GateFacts,
    Offer, SkipReason, UpdateAnswer, UpdatePrompt, WorkEnded,
};
use gamelib_app::Platform;
use gamelib_core::child_env::ChildEnv;
use gamelib_core::shutdown::Shutdown;
use gamelib_engine::config::global_settings_merged;
use gamelib_engine::jsutil::js_truthy;
use serde_json::json;
use tauri_plugin_updater::{Update, UpdaterExt};
use tokio::sync::Notify;

use crate::app_lifecycle::RelaunchLatch;
use crate::boot_native::ONLINE_WAIT_BOUND;
use crate::native_router::{AppOp, NativeHost};
use crate::quit_native::{
    self, render_text, CatalogOfTheMoment, QuitFlight, QuitReads, UpdateTeardown,
};

/// The wait between the first `frontendReady` and the check.
pub(crate) const UPDATE_CHECK_DELAY: Duration = Duration::from_secs(15);

/// The most the one request to the feed may take.
const CHECK_TIMEOUT: Duration = Duration::from_secs(30);

/// The longest wait between two parts of the package. A slow download that keeps moving is not cut off.
const DOWNLOAD_IDLE: Duration = Duration::from_secs(120);

/// The most the whole download may take, however it moves. The plugin sets no limit of its own.
const DOWNLOAD_CEILING: Duration = Duration::from_secs(6 * 60 * 60);

/// The registrant of the wait after `frontendReady`.
const DELAY_REGISTRANT: &str = "app-update-delay";

/// The name of the wait for the network and of the thread that asks the feed.
const CHECK_NAME: &str = "app-update-check";

/// The name of the offer's thread and of the registrant its download holds.
const OFFER_NAME: &str = "app-update";

/// What a download answers once exit has begun.
const EXITING: &str = "the app is exiting";

/// What a download answers when it stops moving.
const STALLED: &str = "no data arrived";

/// A downloaded package, or why there is none.
pub(crate) type PackageDownload<'a> = Pin<Box<dyn Future<Output = Result<Vec<u8>, String>> + 'a>>;

/// The package of one offer. Production is [`FeedPackage`]; a test hands a fake, as the plugin's `Update` cannot be built
/// outside the plugin.
pub(crate) trait UpdatePackage: Send + Sync {
    /// Fetches the package and checks its signature, and notifies `moved` for every part that arrives.
    fn download(&self, moved: Arc<Notify>) -> PackageDownload<'_>;
    /// Installs the fetched bytes. On Windows a successful install does not return.
    fn install(&self, bytes: Vec<u8>) -> Result<(), String>;
}

/// The update the feed answered.
struct FeedPackage(Update);

impl FeedPackage {
    fn new(mut update: Update) -> FeedPackage {
        update.timeout = Some(DOWNLOAD_CEILING);
        FeedPackage(update)
    }
}

impl UpdatePackage for FeedPackage {
    fn download(&self, moved: Arc<Notify>) -> PackageDownload<'_> {
        Box::pin(async move {
            self.0
                .download(move |_, _| moved.notify_one(), || {})
                .await
                .map_err(|error| error.to_string())
        })
    }

    fn install(&self, bytes: Vec<u8>) -> Result<(), String> {
        self.0.install(bytes).map_err(|error| error.to_string())
    }
}

/// Runs `download` to its end, unless no part of the package arrives for `idle`.
async fn unless_stalled(
    download: impl Future<Output = Result<Vec<u8>, String>>,
    moved: &Notify,
    idle: Duration,
) -> Result<Vec<u8>, String> {
    tokio::pin!(download);
    loop {
        tokio::select! {
            biased;
            done = &mut download => return done,
            // A part arrived: the wait starts again.
            _ = moved.notified() => {}
            _ = tokio::time::sleep(idle) => return Err(STALLED.to_string()),
        }
    }
}

/// A value behind a lock whose holder never panics; a poisoned lock still yields it.
fn locked<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// The shell's ports for one offer. Every method blocks, so it runs on the offer's own thread.
pub(crate) struct ShellUpdatePorts {
    host: Arc<dyn NativeHost>,
    reads: Arc<dyn QuitReads>,
    catalog: CatalogOfTheMoment,
    flight: Arc<QuitFlight>,
    latch: &'static RelaunchLatch,
    shutdown: Shutdown,
    package: Box<dyn UpdatePackage>,
    bytes: Mutex<Option<Vec<u8>>>,
    /// Whether the replacement holds a registrant, so that an exit waits for it. Never on Windows: the plugin's hook runs
    /// the exit work on this thread inside the install, and its drain would wait for this thread's own registrant.
    install_holds_registrant: bool,
    /// The claimed quit flight and what ending the work did, while the update may still install.
    teardown: Mutex<Option<(UpdateTeardown, WorkEnded)>>,
}

impl ShellUpdatePorts {
    fn exiting(&self) -> bool {
        self.shutdown.token().is_cancelled()
    }

    /// Frees the quit flight unless running work was ended: then the restart follows and the flight stays claimed. Without
    /// this a failed install would leave the app unquittable behind its own failure box.
    fn release_unless_work_ended(&self) {
        let mut teardown = locked(&self.teardown);
        if !matches!(*teardown, Some((_, WorkEnded::Ended))) {
            *teardown = None;
        }
    }
}

impl AppUpdatePorts for ShellUpdatePorts {
    fn ask_install(&self, prompt: &UpdatePrompt) -> Result<UpdateAnswer, String> {
        if self.exiting() {
            return Ok(UpdateAnswer::NotNow);
        }
        let catalog = (self.catalog)();
        let options = json!({
            "title": render_text(&catalog, &prompt.title),
            "message": render_text(&catalog, &prompt.message),
            "buttons": [
                render_text(&catalog, &prompt.buttons[0]),
                render_text(&catalog, &prompt.buttons[1]),
            ],
        });
        match self.host.app_call(AppOp::DialogMessage, vec![options]) {
            // Only the second button installs; a dismissal (`null`) and anything else is "not now".
            Ok(answer) if answer.as_u64() == Some(1) => Ok(UpdateAnswer::Install),
            Ok(_) => Ok(UpdateAnswer::NotNow),
            Err(error) => {
                shell_log_detail("WARN: updater: the question could not be asked", &error);
                Err(error)
            }
        }
    }

    fn announce_download(&self, notice: &DownloadNotice) {
        if self.exiting() {
            return;
        }
        let catalog = (self.catalog)();
        if let Err(error) = crate::app_shell_native::run_notify(
            &self.host,
            render_text(&catalog, &notice.title),
            render_text(&catalog, &notice.message),
        ) {
            shell_log_detail(
                "WARN: updater: the download notice could not be shown",
                &error,
            );
        }
    }

    fn download(&self) -> Result<(), String> {
        let token = self.shutdown.token();
        let registrant = self.shutdown.register(OFFER_NAME);
        let moved = Arc::new(Notify::new());
        let bytes = tauri::async_runtime::block_on(async {
            tokio::select! {
                biased;
                _ = token.cancelled() => Err(EXITING.to_string()),
                bytes = unless_stalled(
                    self.package.download(Arc::clone(&moved)),
                    &moved,
                    DOWNLOAD_IDLE,
                ) => bytes,
            }
        });
        drop(registrant);
        *locked(&self.bytes) = Some(bytes?);
        Ok(())
    }

    fn end_app_work(&self) -> Result<WorkEnded, String> {
        if self.exiting() {
            return Err(EXITING.to_string());
        }
        let (teardown, work) = quit_native::end_work_for_update(
            &self.flight,
            Arc::clone(&self.host),
            Arc::clone(&self.reads),
            Arc::clone(&self.catalog),
        )?;
        // A person who kept the running work keeps a quittable app: the flight goes back at once.
        if work != WorkEnded::Stayed {
            *locked(&self.teardown) = Some((teardown, work));
        }
        Ok(work)
    }

    fn install(&self) -> Result<(), String> {
        let bytes = locked(&self.bytes)
            .take()
            .ok_or("there is no downloaded package")?;
        // Registered before the exit is read, so an exit that begins after the read waits for the replacement: the plugin
        // swaps the app's own files (99 review WR-02). Released on return, before the restart asks for an exit of its own.
        let _replacing = self
            .install_holds_registrant
            .then(|| self.shutdown.register(OFFER_NAME));
        if self.exiting() {
            return Err(EXITING.to_string());
        }
        self.package.install(bytes)
    }

    fn restart(&self) {
        // An exit somebody asked for is not turned into a restart.
        if self.exiting() {
            return;
        }
        // As `relaunchApp`: an app exit asked for while the restart is under way is dropped.
        self.latch.begin();
        // Called off the main thread, the relaunch asks the event loop to exit and never returns. This thread holds no
        // registrant, so the exit does not wait for it.
        if let Err(error) = self.host.app_call(AppOp::Relaunch, Vec::new()) {
            self.latch.clear();
            *locked(&self.teardown) = None;
            shell_log_detail("WARN: updater: the restart failed", &error);
        }
    }

    fn show_failure(&self, prompt: &FailurePrompt) {
        self.release_unless_work_ended();
        if self.exiting() {
            return;
        }
        let catalog = (self.catalog)();
        let options = json!({
            "title": render_text(&catalog, &prompt.title),
            "message": render_text(&catalog, &prompt.message),
            "kind": "error",
        });
        if let Err(error) = self.host.app_call(AppOp::DialogMessage, vec![options]) {
            shell_log_detail("WARN: updater: the failure box could not be shown", &error);
        }
    }

    fn log_error(&self, message: &str) {
        // The crate writes `updater: <step> failed: <raw error>`; only what stands before the error may reach gamelib.log.
        let category = message
            .split_once(" failed: ")
            .map_or("updater: a step", |(category, _)| category);
        shell_log_detail(&format!("WARN: {category} failed"), &message);
    }
}

/// A check held until the window is there.
type Check = Box<dyn FnOnce() + Send>;

/// The one held check of a process. Taking it is what makes a release happen once.
pub(crate) struct Held(Mutex<Option<Check>>);

impl Held {
    pub(crate) const fn new() -> Held {
        Held(Mutex::new(None))
    }

    fn hold(&self, check: Check) {
        *locked(&self.0) = Some(check);
    }

    fn take(&self) -> Option<Check> {
        locked(&self.0).take()
    }
}

static HELD: Held = Held::new();

/// Waits `delay`, then runs `check`. An exit that begins first ends the wait with nothing run. The registrant is held only
/// for the wait.
async fn check_after(shutdown: Shutdown, delay: Duration, check: Check) {
    let token = shutdown.token();
    let registrant = shutdown.register(DELAY_REGISTRANT);
    let waited = tokio::select! {
        biased;
        _ = token.cancelled() => false,
        _ = tokio::time::sleep(delay) => true,
    };
    drop(registrant);
    if waited {
        check();
    }
}

/// [`on_frontend_ready`] over its held check, shutdown and runtime.
fn on_frontend_ready_in<F>(
    held: &Held,
    shutdown: &Shutdown,
    spawn: impl FnOnce(Pin<Box<dyn Future<Output = ()> + Send>>) -> F,
) -> Option<F> {
    let check = held.take()?;
    Some(spawn(Box::pin(check_after(
        shutdown.clone(),
        UPDATE_CHECK_DELAY,
        check,
    ))))
}

/// The window is there: releases the held check, once per process. With nothing held it does nothing.
pub(crate) fn on_frontend_ready() {
    drop(on_frontend_ready_in(
        &HELD,
        gamelib_core::shutdown::global(),
        tauri::async_runtime::spawn,
    ));
}

/// The `checkForUpdatesOnStartup` setting, or `None` while the engine is not ready.
fn check_on_startup() -> Option<bool> {
    let engine = crate::engine_dispatch::engine_ctx()?;
    let settings = global_settings_merged(engine, &crate::settings_native::boot_facts());
    Some(
        settings
            .get("checkForUpdatesOnStartup")
            .is_some_and(js_truthy),
    )
}

/// The volume holding a path, as far as replacing an app on it goes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Volume {
    device: u64,
    read_only: bool,
}

/// The volume holding `path`, or `None` when it cannot be read.
#[cfg(unix)]
fn volume_of(path: &Path) -> Option<Volume> {
    use std::os::unix::ffi::OsStrExt;
    use std::os::unix::fs::MetadataExt;

    let device = std::fs::metadata(path).ok()?.dev();
    let name = std::ffi::CString::new(path.as_os_str().as_bytes()).ok()?;
    // SAFETY: `statvfs` is a plain C struct that all zeroes fills validly, `name` is NUL-terminated and outlives the
    // call, and the struct is read only when the call succeeded.
    let flags = unsafe {
        let mut volume: libc::statvfs = std::mem::zeroed();
        (libc::statvfs(name.as_ptr(), &mut volume) == 0).then_some(volume.f_flag)?
    };
    Some(Volume {
        device,
        read_only: flags & libc::ST_RDONLY != 0,
    })
}

/// Windows has no `.app` to replace.
#[cfg(not(unix))]
fn volume_of(_path: &Path) -> Option<Volume> {
    None
}

/// Whether the plugin can replace the bundle `exe` runs from, asked before anything is offered: by the install the running
/// work has been ended. The plugin moves the old bundle into `temp_dir` and the new one out of it with a rename, which works
/// only within one volume that can be written, so a disk image, another disk and a translocated copy cannot be replaced.
/// For a program in no bundle it would take the program's own folder for the app (99 review WR-04).
fn mac_replaceable(
    exe: Option<&Path>,
    temp_dir: &Path,
    volume: impl Fn(&Path) -> Option<Volume>,
) -> bool {
    let Some(exe) = exe else {
        return false;
    };
    let Some(contents) = exe
        .parent()
        .filter(|folder| folder.ends_with("Contents/MacOS"))
        .and_then(Path::parent)
    else {
        return false;
    };
    let Some(bundle) = contents
        .parent()
        .filter(|bundle| bundle.extension().is_some_and(|ext| ext == "app"))
    else {
        return false;
    };
    // macOS runs a quarantined app that was never moved from a read-only copy under this folder.
    if bundle
        .components()
        .any(|part| part.as_os_str() == "AppTranslocation")
    {
        return false;
    }
    let holder = bundle.parent().and_then(&volume);
    matches!(
        (holder, volume(temp_dir)),
        (Some(app), Some(temp)) if !app.read_only && app.device == temp.device
    )
}

/// Whether this install can replace itself. macOS replaces the `.app`, where [`mac_replaceable`] says it can, and Windows
/// runs the installer; on Linux the plugin can only replace an AppImage, the one [`running_appimage`] answers, so a
/// package or a plain build is left to its own package manager.
fn updatable_in_place(platform: Platform, appimage: Option<&Path>, mac_replaceable: bool) -> bool {
    match platform {
        Platform::Mac => mac_replaceable,
        Platform::Windows => true,
        Platform::Linux => appimage.is_some_and(Path::is_file),
    }
}

/// The AppImage this process is really running from: what `APPIMAGE` names, and only when `env` says this process runs from
/// an AppImage (`APPDIR` set and the executable under it). Every child of any AppImage inherits `APPIMAGE`, and the plugin
/// writes the new GameLib over whatever it names, so a GameLib build started from another AppImage's terminal must not
/// read it as its own (99 review CR-01).
fn running_appimage(env: &ChildEnv, appimage: Option<PathBuf>) -> Option<PathBuf> {
    appimage.filter(|_| env.is_active())
}

/// The facts of one start over what it was started with. `arguments` are the program's, without its own name.
fn gate_facts(
    dev_build: bool,
    no_gui: bool,
    arguments: &[String],
    check_on_startup: Option<bool>,
    platform: Platform,
    appimage: Option<&Path>,
    mac_replaceable: bool,
) -> GateFacts {
    GateFacts {
        dev_build,
        no_gui,
        started_by_link: arguments
            .iter()
            .any(|argument| argument.starts_with("gamelib://")),
        check_on_startup,
        updatable_in_place: updatable_in_place(platform, appimage, mac_replaceable),
    }
}

/// [`gate_facts`] for this process.
fn process_gate_facts(no_gui: bool) -> GateFacts {
    let platform = if cfg!(target_os = "macos") {
        Platform::Mac
    } else if cfg!(windows) {
        Platform::Windows
    } else {
        Platform::Linux
    };
    let appimage = running_appimage(
        &ChildEnv::current(),
        std::env::var_os("APPIMAGE").map(PathBuf::from),
    );
    gate_facts(
        tauri::is_dev(),
        no_gui,
        &std::env::args().skip(1).collect::<Vec<_>>(),
        check_on_startup(),
        platform,
        appimage.as_deref(),
        mac_replaceable(
            std::env::current_exe().ok().as_deref(),
            &std::env::temp_dir(),
            volume_of,
        ),
    )
}

/// Called once from `run_setup`: decides whether this start checks at all, and holds the check if it does. Makes no request.
pub(crate) fn start(app: &AppHandle, no_gui: bool) {
    if let Some(reason) = skip_reason(&process_gate_facts(no_gui)) {
        shell_log(&format!("updater: skipped ({})", reason.word()));
        return;
    }
    let app = app.clone();
    HELD.hold(Box::new(move || check_when_online(app)));
}

/// Asks the feed once the network is there.
fn check_when_online(app: AppHandle) {
    let Some(owner) = crate::connectivity_native::owner() else {
        shell_log("WARN: updater: skipped (the connectivity owner is not running)");
        return;
    };
    owner.run_once_when_online(CHECK_NAME, ONLINE_WAIT_BOUND, move || check(app));
}

/// The one request to the feed. `None` is nothing newer than the running version.
async fn ask_feed(app: &AppHandle) -> Result<Option<Update>, String> {
    let hook = app.clone();
    let updater = app
        .updater_builder()
        .timeout(CHECK_TIMEOUT)
        // Windows only: the installer ends the process itself, so the exit work runs here.
        .on_before_exit(move || crate::exit_work_before_installer(&hook))
        .build()
        .map_err(|error| error.to_string())?;
    updater.check().await.map_err(|error| error.to_string())
}

/// Runs `ask` unless a link started GameLib. It is read here, at check time, and not with the facts [`start`] reads: macOS
/// hands the starting link over after setup, and the check comes long after the window is ready, when the mark is final.
fn unless_started_by_a_link(started: &AtomicBool, ask: impl FnOnce()) {
    if started.load(Ordering::SeqCst) {
        shell_log(&format!(
            "updater: skipped ({})",
            SkipReason::StartedByLink.word()
        ));
        return;
    }
    ask();
}

/// The check, on the thread `run_once_when_online` gave it, which holds its registrant until this returns.
fn check(app: AppHandle) {
    unless_started_by_a_link(crate::links_native::start_link(), move || check_feed(app));
}

/// One request to the feed; a found offer is handed to a thread of its own.
fn check_feed(app: AppHandle) {
    let token = gamelib_core::shutdown::global().token();
    let answered = tauri::async_runtime::block_on(async {
        tokio::select! {
            biased;
            _ = token.cancelled() => None,
            answered = ask_feed(&app) => Some(answered),
        }
    });
    let update = match answered {
        None => return,
        Some(Err(error)) => {
            shell_log_detail("updater: the check failed", &error);
            return;
        }
        Some(Ok(None)) => {
            shell_log("updater: up to date");
            return;
        }
        Some(Ok(Some(update))) => update,
    };
    let Some(offer) = offer_from(Some(&update.version)) else {
        shell_log_detail(
            "updater: the check failed",
            &"the feed's version is not well formed",
        );
        return;
    };
    shell_log(&format!("updater: {} offered", offer.version));
    offer_on_thread(app, offer, update);
}

/// Runs the offer on a thread named `app-update` that holds no registrant.
fn offer_on_thread(app: AppHandle, offer: Offer, update: Update) {
    let ports = ShellUpdatePorts {
        host: Arc::new(crate::native_router::AppNativeHost(app)),
        reads: Arc::new(quit_native::DispatchQuitReads),
        catalog: Arc::new(quit_native::production_catalog),
        flight: Arc::clone(quit_native::flight()),
        latch: crate::app_lifecycle::relaunch_latch(),
        shutdown: gamelib_core::shutdown::global().clone(),
        package: Box::new(FeedPackage::new(update)),
        bytes: Mutex::new(None),
        install_holds_registrant: !cfg!(windows),
        teardown: Mutex::new(None),
    };
    // The thread ends by itself, or with the process.
    let spawned = thread::Builder::new()
        .name(OFFER_NAME.to_string())
        .spawn(move || {
            run_offer(&ports, &offer);
        });
    if let Err(error) = spawned {
        shell_log_detail("WARN: updater: could not start the update thread", &error);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::downloads_dispatch::STARTUP_DELAY;
    use gamelib_app::app_update::{UpdateOutcome, UpdateStep};
    use gamelib_i18n::Catalog;
    use serde_json::Value;
    use std::collections::VecDeque;
    use std::sync::atomic::AtomicUsize;

    type Log = Arc<Mutex<Vec<String>>>;

    fn record(log: &Log, entry: impl Into<String>) {
        log.lock().unwrap().push(entry.into());
    }

    /// A host that records every operation and answers the boxes in the scripted order.
    struct FakeHost {
        log: Log,
        answers: Mutex<VecDeque<Value>>,
        dialogs: Mutex<Vec<Value>>,
        /// Kept apart from the log: a notification is delivered on a thread of its own.
        notices: Mutex<Vec<Vec<Value>>>,
        relaunch: Result<(), String>,
    }

    impl NativeHost for FakeHost {
        fn open_url(&self, _url: String) {}
        fn reveal_path(&self, _path: String) {}
        fn app_call(&self, op: AppOp, args: Vec<Value>) -> Result<Value, String> {
            match op {
                AppOp::DialogMessage => {
                    let shown = args[0].clone();
                    record(
                        &self.log,
                        format!("box {}", shown["title"].as_str().unwrap_or_default()),
                    );
                    self.dialogs.lock().unwrap().push(shown);
                    Ok(self
                        .answers
                        .lock()
                        .unwrap()
                        .pop_front()
                        .unwrap_or(Value::Null))
                }
                AppOp::Relaunch => {
                    record(&self.log, "relaunch");
                    self.relaunch.clone().map(|()| Value::Null)
                }
                AppOp::Notify => {
                    self.notices.lock().unwrap().push(args);
                    Ok(Value::Null)
                }
                AppOp::ExitApp => {
                    record(&self.log, "exit");
                    Ok(Value::Null)
                }
                _ => Err("not faked".to_string()),
            }
        }
    }

    /// Reads that report a running download, or nothing.
    struct FakeReads {
        log: Log,
        downloading: bool,
    }

    impl QuitReads for FakeReads {
        fn downloads_running(&self) -> Result<Value, String> {
            Ok(json!(self.downloading))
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
            record(&self.log, "mark-quitting");
            Ok(())
        }
        fn stop_games(&self, _games: &[(String, String)]) -> Result<u32, String> {
            Ok(0)
        }
        fn kill_tracked(&self) -> Result<u32, String> {
            record(&self.log, "kill");
            Ok(0)
        }
    }

    struct FakePackage {
        log: Log,
        /// `None` never finishes.
        download: Option<Result<Vec<u8>, String>>,
        install: Result<(), String>,
        shutdown: Shutdown,
        /// What an exit would wait for while the install ran.
        held_at_install: Arc<Mutex<Vec<Vec<&'static str>>>>,
    }

    impl UpdatePackage for FakePackage {
        fn download(&self, _moved: Arc<Notify>) -> PackageDownload<'_> {
            record(&self.log, "download");
            match self.download.clone() {
                Some(answer) => Box::pin(std::future::ready(answer)),
                None => Box::pin(std::future::pending()),
            }
        }
        fn install(&self, bytes: Vec<u8>) -> Result<(), String> {
            record(&self.log, format!("install {bytes:?}"));
            self.held_at_install
                .lock()
                .unwrap()
                .push(self.shutdown.held());
            self.install.clone()
        }
    }

    /// What one rig is scripted with.
    struct Script {
        answers: Vec<Value>,
        downloading: bool,
        download: Option<Result<Vec<u8>, String>>,
        install: Result<(), String>,
        relaunch: Result<(), String>,
    }

    impl Script {
        /// The person says yes to both boxes while a download runs, and every step works.
        fn accepting() -> Script {
            Script {
                answers: vec![json!(1), json!(1)],
                downloading: true,
                download: Some(Ok(vec![7])),
                install: Ok(()),
                relaunch: Ok(()),
            }
        }
    }

    struct Rig {
        ports: ShellUpdatePorts,
        log: Log,
        host: Arc<FakeHost>,
        held_at_install: Arc<Mutex<Vec<Vec<&'static str>>>>,
    }

    impl Rig {
        fn new(script: Script) -> Rig {
            let log: Log = Default::default();
            let host = Arc::new(FakeHost {
                log: Arc::clone(&log),
                answers: Mutex::new(script.answers.into()),
                dialogs: Mutex::new(Vec::new()),
                notices: Mutex::new(Vec::new()),
                relaunch: script.relaunch,
            });
            let shutdown = Shutdown::new();
            let held_at_install: Arc<Mutex<Vec<Vec<&'static str>>>> = Default::default();
            let ports = ShellUpdatePorts {
                host: Arc::clone(&host) as Arc<dyn NativeHost>,
                reads: Arc::new(FakeReads {
                    log: Arc::clone(&log),
                    downloading: script.downloading,
                }),
                catalog: Arc::new(|| Arc::new(Catalog::default())),
                flight: Arc::new(QuitFlight::new()),
                // Its own latch: the process's one is read by `app_exit`'s tests.
                latch: Box::leak(Box::new(RelaunchLatch::new())),
                shutdown: shutdown.clone(),
                package: Box::new(FakePackage {
                    log: Arc::clone(&log),
                    download: script.download,
                    install: script.install,
                    shutdown,
                    held_at_install: Arc::clone(&held_at_install),
                }),
                bytes: Mutex::new(None),
                install_holds_registrant: true,
                teardown: Mutex::new(None),
            };
            Rig {
                ports,
                log,
                host,
                held_at_install,
            }
        }

        fn run(&self) -> UpdateOutcome {
            run_offer(
                &self.ports,
                &Offer {
                    version: "0.16.1".to_string(),
                },
            )
        }

        fn calls(&self) -> Vec<String> {
            self.log.lock().unwrap().clone()
        }

        /// Whether a quit gesture could start now.
        fn quit_could_start(&self) -> bool {
            quit_native::end_work_for_update(
                &self.ports.flight,
                Arc::clone(&self.ports.host),
                Arc::new(FakeReads {
                    log: Default::default(),
                    downloading: false,
                }),
                Arc::clone(&self.ports.catalog),
            )
            .is_ok()
        }
    }

    const UPDATE_BOX: &str = "box Update available";
    const QUIT_BOX: &str = "box Exit";
    const FAILED_BOX: &str = "box Update failed";

    #[test]
    fn an_accepted_update_asks_downloads_asks_to_quit_installs_and_relaunches() {
        let rig = Rig::new(Script::accepting());
        assert_eq!(rig.run(), UpdateOutcome::Restarting);
        assert_eq!(
            rig.calls(),
            [
                UPDATE_BOX,
                "download",
                QUIT_BOX,
                "mark-quitting",
                "kill",
                "install [7]",
                "relaunch",
            ]
        );
        let dialogs = rig.host.dialogs.lock().unwrap();
        assert_eq!(dialogs[0]["buttons"], json!(["Not now", "Install"]));
        assert_eq!(
            dialogs[0]["message"],
            json!("GameLib 0.16.1 is available. If you install it, GameLib downloads the update, closes and starts again.")
        );
        assert!(rig.ports.latch.is_set(), "an exit asked now is dropped");
        assert!(!rig.quit_could_start(), "the flight is held to the restart");
    }

    #[test]
    fn with_nothing_running_there_is_no_quit_question() {
        let rig = Rig::new(Script {
            downloading: false,
            ..Script::accepting()
        });
        assert_eq!(rig.run(), UpdateOutcome::Restarting);
        assert_eq!(
            rig.calls(),
            [UPDATE_BOX, "download", "install [7]", "relaunch"]
        );
    }

    #[test]
    fn not_now_and_a_dismissal_download_nothing() {
        for answer in [json!(0), Value::Null, json!(2), json!("1")] {
            let rig = Rig::new(Script {
                answers: vec![answer.clone()],
                ..Script::accepting()
            });
            assert_eq!(rig.run(), UpdateOutcome::Declined, "{answer}");
            assert_eq!(rig.calls(), [UPDATE_BOX]);
        }
    }

    #[test]
    fn keeping_the_running_download_installs_nothing_and_frees_the_flight() {
        let rig = Rig::new(Script {
            answers: vec![json!(1), json!(0)],
            ..Script::accepting()
        });
        assert_eq!(rig.run(), UpdateOutcome::Stayed);
        assert_eq!(rig.calls(), [UPDATE_BOX, "download", QUIT_BOX]);
        assert!(rig.quit_could_start());
    }

    #[test]
    fn a_quit_that_is_already_open_stops_the_update() {
        let rig = Rig::new(Script::accepting());
        let held = quit_native::end_work_for_update(
            &rig.ports.flight,
            Arc::clone(&rig.ports.host),
            Arc::new(FakeReads {
                log: Default::default(),
                downloading: false,
            }),
            Arc::clone(&rig.ports.catalog),
        );
        assert!(held.is_ok());
        assert_eq!(rig.run(), UpdateOutcome::Failed(UpdateStep::EndWork));
        assert_eq!(rig.calls(), [UPDATE_BOX, "download", FAILED_BOX]);
    }

    #[test]
    fn a_failed_install_with_nothing_ended_frees_the_flight_and_stays() {
        let rig = Rig::new(Script {
            downloading: false,
            install: Err("no space".to_string()),
            ..Script::accepting()
        });
        assert_eq!(rig.run(), UpdateOutcome::Failed(UpdateStep::Install));
        assert_eq!(
            rig.calls(),
            [UPDATE_BOX, "download", "install [7]", FAILED_BOX]
        );
        assert!(rig.quit_could_start());
    }

    #[test]
    fn a_failed_install_after_work_was_ended_relaunches() {
        let rig = Rig::new(Script {
            install: Err("no space".to_string()),
            ..Script::accepting()
        });
        assert_eq!(rig.run(), UpdateOutcome::Failed(UpdateStep::Install));
        assert_eq!(
            rig.calls()[5..],
            ["install [7]", FAILED_BOX, "relaunch"],
            "after the two boxes and the teardown"
        );
        assert!(!rig.quit_could_start());
    }

    #[test]
    fn a_relaunch_that_fails_leaves_a_quittable_app() {
        let rig = Rig::new(Script {
            relaunch: Err("refused".to_string()),
            ..Script::accepting()
        });
        rig.run();
        assert!(!rig.ports.latch.is_set());
        assert!(rig.quit_could_start());
    }

    #[test]
    fn a_failed_download_ends_nothing() {
        let rig = Rig::new(Script {
            download: Some(Err("offline".to_string())),
            ..Script::accepting()
        });
        assert_eq!(rig.run(), UpdateOutcome::Failed(UpdateStep::Download));
        assert_eq!(rig.calls(), [UPDATE_BOX, "download", FAILED_BOX]);
    }

    #[test]
    fn an_exit_ends_a_stalled_download_releases_its_registrant_and_shows_no_box() {
        let rig = Rig::new(Script {
            download: None,
            ..Script::accepting()
        });
        let shutdown = rig.ports.shutdown.clone();
        let log = Arc::clone(&rig.log);
        let exit = thread::spawn(move || {
            while !log.lock().unwrap().iter().any(|entry| entry == "download") {
                thread::sleep(Duration::from_millis(5));
            }
            shutdown.drain(Duration::from_secs(5))
        });
        assert_eq!(rig.run(), UpdateOutcome::Failed(UpdateStep::Download));
        assert!(
            exit.join().unwrap().is_empty(),
            "no registrant outlives the cancel"
        );
        assert_eq!(rig.calls(), [UPDATE_BOX, "download"]);
    }

    #[test]
    fn no_box_is_shown_once_the_app_is_exiting() {
        let rig = Rig::new(Script::accepting());
        rig.ports.shutdown.token().cancel();
        assert_eq!(rig.run(), UpdateOutcome::Declined);
        assert!(rig.calls().is_empty());
    }

    #[test]
    fn an_exit_waits_for_the_replacement_and_not_for_the_restart() {
        let rig = Rig::new(Script::accepting());
        assert_eq!(rig.run(), UpdateOutcome::Restarting);
        assert_eq!(*rig.held_at_install.lock().unwrap(), [vec![OFFER_NAME]]);
        assert!(rig.ports.shutdown.held().is_empty());
    }

    #[test]
    fn the_windows_install_holds_nothing_its_own_exit_work_would_wait_for() {
        let mut rig = Rig::new(Script::accepting());
        rig.ports.install_holds_registrant = false;
        assert_eq!(rig.run(), UpdateOutcome::Restarting);
        assert_eq!(
            *rig.held_at_install.lock().unwrap(),
            [Vec::<&'static str>::new()]
        );
        assert!(this_module().contains("install_holds_registrant: !cfg!(windows),"));
    }

    #[test]
    fn an_exit_that_has_begun_stops_the_install_and_the_restart() {
        let rig = Rig::new(Script::accepting());
        *rig.ports.bytes.lock().unwrap() = Some(vec![7]);
        rig.ports.shutdown.token().cancel();
        assert_eq!(rig.ports.install(), Err(EXITING.to_string()));
        rig.ports.restart();
        assert!(rig.calls().is_empty(), "{:?}", rig.calls());
        assert!(!rig.ports.latch.is_set());
        assert!(rig.ports.shutdown.held().is_empty());
    }

    #[test]
    fn an_accepted_update_says_that_it_is_downloading() {
        let rig = Rig::new(Script::accepting());
        rig.run();
        let waited = std::time::Instant::now();
        while rig.host.notices.lock().unwrap().is_empty() && waited.elapsed().as_secs() < 5 {
            thread::sleep(Duration::from_millis(5));
        }
        assert_eq!(
            *rig.host.notices.lock().unwrap(),
            [vec![
                json!("Downloading update"),
                json!("GameLib 0.16.1 is downloading. GameLib closes and starts again when the download is done."),
            ]]
        );
    }

    #[test]
    fn a_slow_download_that_keeps_moving_is_not_cut_off() {
        run_paused(async {
            let moved = Notify::new();
            let download = async {
                // Forty minutes in all, a part every 100 seconds.
                for _ in 0..24 {
                    tokio::time::sleep(Duration::from_secs(100)).await;
                    moved.notify_one();
                }
                Ok(vec![7])
            };
            assert_eq!(
                unless_stalled(download, &moved, DOWNLOAD_IDLE).await,
                Ok(vec![7])
            );
        });
    }

    #[test]
    fn the_feed_package_reports_each_part_and_has_a_ceiling() {
        let module = this_module();
        assert!(module.contains(".download(move |_, _| moved.notify_one(), || {})"));
        assert!(module.contains("update.timeout = Some(DOWNLOAD_CEILING);"));
    }

    #[test]
    fn a_download_that_stops_moving_is_ended() {
        run_paused(async {
            let moved = Notify::new();
            let download = async {
                moved.notify_one();
                std::future::pending::<Result<Vec<u8>, String>>().await
            };
            let started = tokio::time::Instant::now();
            assert_eq!(
                unless_stalled(download, &moved, DOWNLOAD_IDLE).await,
                Err(STALLED.to_string())
            );
            assert_eq!(started.elapsed().as_secs(), DOWNLOAD_IDLE.as_secs());
        });
    }

    /// Lets the spawned tasks run up to their next wait without moving the paused clock.
    async fn settle() {
        for _ in 0..16 {
            tokio::task::yield_now().await;
        }
    }

    fn run_paused(test: impl Future<Output = ()>) {
        tokio::runtime::Builder::new_current_thread()
            .enable_time()
            .start_paused(true)
            .build()
            .expect("a runtime")
            .block_on(test);
    }

    fn counting(held: &Held) -> Arc<AtomicUsize> {
        let ran = Arc::new(AtomicUsize::new(0));
        let count = Arc::clone(&ran);
        held.hold(Box::new(move || {
            count.fetch_add(1, Ordering::SeqCst);
        }));
        ran
    }

    #[test]
    fn the_check_runs_once_fifteen_seconds_after_the_first_frontend_ready() {
        run_paused(async {
            let held = Held::new();
            let ran = counting(&held);
            let shutdown = Shutdown::new();

            tokio::time::advance(Duration::from_secs(60)).await;
            settle().await;
            assert_eq!(ran.load(Ordering::SeqCst), 0, "not before the window");

            let first = on_frontend_ready_in(&held, &shutdown, tokio::spawn);
            settle().await;
            tokio::time::advance(Duration::from_millis(14_900)).await;
            settle().await;
            assert_eq!(ran.load(Ordering::SeqCst), 0, "not within 15 s");

            tokio::time::advance(Duration::from_millis(200)).await;
            first
                .expect("a check was held")
                .await
                .expect("the delay task ended");
            assert_eq!(ran.load(Ordering::SeqCst), 1);

            assert!(on_frontend_ready_in(&held, &shutdown, tokio::spawn).is_none());
            tokio::time::advance(Duration::from_secs(60)).await;
            settle().await;
            assert_eq!(ran.load(Ordering::SeqCst), 1);
        });
    }

    #[test]
    fn an_exit_during_the_wait_means_no_check() {
        run_paused(async {
            let held = Held::new();
            let ran = counting(&held);
            let shutdown = Shutdown::new();
            let task =
                on_frontend_ready_in(&held, &shutdown, tokio::spawn).expect("a check was held");
            settle().await;
            tokio::time::advance(Duration::from_secs(2)).await;
            shutdown.token().cancel();
            task.await.expect("the delay task ended");
            tokio::time::advance(Duration::from_secs(60)).await;
            assert_eq!(ran.load(Ordering::SeqCst), 0);
        });
    }

    // ---- The gate's facts per operating system (99-06 Task 3). ----

    const EVERY_PLATFORM: [Platform; 3] = [Platform::Mac, Platform::Windows, Platform::Linux];

    /// A file that exists, standing for the AppImage.
    fn an_existing_file() -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("Cargo.toml")
    }

    /// The reason a start that is otherwise clear would be skipped.
    fn skipped(
        arguments: &[&str],
        setting: Option<bool>,
        platform: Platform,
        appimage: Option<&Path>,
    ) -> Option<SkipReason> {
        let arguments: Vec<String> = arguments.iter().map(|a| a.to_string()).collect();
        skip_reason(&gate_facts(
            false, false, &arguments, setting, platform, appimage, true,
        ))
    }

    #[test]
    fn a_clear_start_checks_on_all_three_systems() {
        let file = an_existing_file();
        for platform in EVERY_PLATFORM {
            assert_eq!(
                skipped(&["--some-flag"], Some(true), platform, Some(&file)),
                None,
                "{platform:?}"
            );
        }
        // Only Linux asks for the AppImage.
        assert_eq!(skipped(&[], Some(true), Platform::Mac, None), None);
        assert_eq!(skipped(&[], Some(true), Platform::Windows, None), None);
    }

    #[test]
    fn linux_checks_only_as_an_appimage_that_exists() {
        let missing = an_existing_file().with_file_name("no-such.AppImage");
        let folder = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
        for appimage in [
            None,
            Some(missing.as_path()),
            Some(folder.as_path()),
            Some(Path::new("")),
        ] {
            assert_eq!(
                skipped(&[], Some(true), Platform::Linux, appimage),
                Some(SkipReason::NotUpdatableInPlace),
                "{appimage:?}"
            );
        }
    }

    const BUNDLE_EXE: &str = "/Applications/GameLib.app/Contents/MacOS/gamelib-shell";

    /// Whether the bundle of `exe` can be replaced when every path but the temporary folder is on `bundle`.
    fn replaceable(exe: &str, bundle: Option<Volume>) -> bool {
        let temp_dir = Path::new("/private/var/folders/x/T");
        mac_replaceable(Some(Path::new(exe)), temp_dir, |path| {
            if path == temp_dir {
                Some(Volume {
                    device: 1,
                    read_only: false,
                })
            } else {
                bundle
            }
        })
    }

    const SAME_VOLUME: Option<Volume> = Some(Volume {
        device: 1,
        read_only: false,
    });

    #[test]
    fn a_bundle_on_a_writable_volume_with_the_temporary_folder_can_be_replaced() {
        assert!(replaceable(BUNDLE_EXE, SAME_VOLUME));
        assert!(replaceable(
            "/Users/u/Applications/My GameLib.app/Contents/MacOS/gamelib-shell",
            SAME_VOLUME
        ));
    }

    #[test]
    fn a_read_only_translocated_or_other_volume_location_is_not_offered_an_update() {
        // The mounted disk image: read-only, and a volume of its own.
        let image = Some(Volume {
            device: 2,
            read_only: true,
        });
        assert!(!replaceable(
            "/Volumes/GameLib/GameLib.app/Contents/MacOS/gamelib-shell",
            image
        ));
        assert!(!replaceable(
            BUNDLE_EXE,
            Some(Volume {
                device: 1,
                read_only: true
            })
        ));
        // A writable external disk: the plugin's rename cannot cross volumes.
        assert!(!replaceable(
            BUNDLE_EXE,
            Some(Volume {
                device: 2,
                read_only: false
            })
        ));
        assert!(!replaceable(
            "/private/var/folders/x/T/AppTranslocation/0A-1B/d/GameLib.app/Contents/MacOS/gamelib-shell",
            SAME_VOLUME
        ));
        assert!(!replaceable(BUNDLE_EXE, None));
        assert_eq!(
            skip_reason(&gate_facts(
                false,
                false,
                &[],
                Some(true),
                Platform::Mac,
                None,
                false
            )),
            Some(SkipReason::NotUpdatableInPlace)
        );
    }

    /// The plugin takes the folder of a program that is in no bundle for the app, and would replace that folder.
    #[test]
    fn a_program_outside_a_bundle_is_not_offered_an_update() {
        for exe in [
            "/Users/u/GameLib/src-tauri/target/release/gamelib-shell",
            "/Applications/GameLib.app/Contents/gamelib-shell",
            "/Applications/GameLib/Contents/MacOS/gamelib-shell",
            "gamelib-shell",
        ] {
            assert!(!replaceable(exe, SAME_VOLUME), "{exe}");
        }
        assert!(!mac_replaceable(None, Path::new("/tmp"), |_| SAME_VOLUME));
    }

    #[cfg(unix)]
    #[test]
    fn the_volume_of_a_folder_is_read_from_the_system() {
        let temp = volume_of(&std::env::temp_dir()).expect("the temporary folder's volume");
        assert!(!temp.read_only);
        assert_eq!(volume_of(Path::new("/no/such/folder")), None);
        // macOS mounts its system volume read-only.
        #[cfg(target_os = "macos")]
        assert!(
            volume_of(Path::new("/"))
                .expect("the system volume")
                .read_only
        );
    }

    /// The environment a process whose executable is `exe` reads, with `APPDIR` naming `appdir`.
    fn env_of(appdir: Option<&str>, exe: &str) -> ChildEnv {
        ChildEnv::from_parts(
            appdir.map(|dir| ("APPDIR".into(), dir.into())),
            Some(Path::new(exe)),
        )
    }

    #[test]
    fn an_inherited_appimage_is_not_replaced() {
        // A file that exists stands for another application's AppImage, inherited through its terminal.
        let other = an_existing_file();
        for appdir in [None, Some("/tmp/.mount_EditorAbCdEf")] {
            let env = env_of(appdir, "/home/u/GameLib/target/release/gamelib-shell");
            let appimage = running_appimage(&env, Some(other.clone()));
            assert_eq!(
                skipped(&[], Some(true), Platform::Linux, appimage.as_deref()),
                Some(SkipReason::NotUpdatableInPlace),
                "{appdir:?}"
            );
        }
    }

    #[test]
    fn a_published_appimage_still_updates_also_after_it_relaunched_itself() {
        let own = an_existing_file();
        // The second env is the one after a self-update: the old mount's entries are still in the list variables.
        let first = env_of(
            Some("/tmp/.mount_GameLiAbCdEf"),
            "/tmp/.mount_GameLiAbCdEf/usr/bin/gamelib-shell",
        );
        let relaunched = ChildEnv::from_parts(
            [
                ("APPDIR".into(), "/tmp/.mount_GameLiGhIjKl".into()),
                (
                    "PATH".into(),
                    "/tmp/.mount_GameLiGhIjKl/usr/bin:/tmp/.mount_GameLiAbCdEf/usr/bin:/usr/bin"
                        .into(),
                ),
            ],
            Some(Path::new("/tmp/.mount_GameLiGhIjKl/usr/bin/gamelib-shell")),
        );
        for env in [first, relaunched] {
            let appimage = running_appimage(&env, Some(own.clone()));
            assert_eq!(
                skipped(&[], Some(true), Platform::Linux, appimage.as_deref()),
                None
            );
        }
    }

    /// Windows and Linux give the starting link to the new process as an argument. macOS does not: see the next test.
    #[test]
    fn a_start_by_a_link_argument_is_skipped_on_windows_and_linux() {
        let file = an_existing_file();
        for platform in [Platform::Windows, Platform::Linux] {
            assert_eq!(
                skipped(
                    &["--some-flag", "gamelib://launch?appName=1"],
                    Some(true),
                    platform,
                    Some(&file)
                ),
                Some(SkipReason::StartedByLink),
                "{platform:?}"
            );
        }
    }

    /// How often the feed is asked after `links`, each a (source, window ready) pair, have been received.
    fn asked_after(links: &[(&str, bool)]) -> usize {
        let started = AtomicBool::new(false);
        for (source, ready) in links {
            crate::links_native::note_start_link(&started, source, *ready);
        }
        let mut asked = 0;
        unless_started_by_a_link(&started, || asked += 1);
        asked
    }

    #[test]
    fn a_start_by_a_link_the_os_delivers_as_an_event_is_not_checked() {
        // The macOS cold start: no argument says so, so the facts at setup let it through.
        assert_eq!(skipped(&[], Some(true), Platform::Mac, None), None);
        // The event then arrives before the window is ready.
        assert_eq!(asked_after(&[("OS deep link", false)]), 0);
        assert_eq!(asked_after(&[("cold start", false)]), 0);
        // A later link does not undo it.
        assert_eq!(
            asked_after(&[("OS deep link", false), ("OS deep link", true)]),
            0
        );
    }

    #[test]
    fn a_link_to_a_running_gamelib_is_not_a_start_by_a_link() {
        assert_eq!(asked_after(&[]), 1);
        assert_eq!(asked_after(&[("OS deep link", true)]), 1);
        for source in ["second instance", "windows pipe"] {
            assert_eq!(asked_after(&[(source, false)]), 1, "{source}");
        }
    }

    #[test]
    fn every_received_link_is_noted_before_it_is_handled() {
        let links = code(include_str!("links_native.rs"));
        let body = fn_body(&links, "pub(crate) fn dispatch(");
        assert!(body.contains("note_start_link(start_link(), source, ready.is_ready());"));
    }

    #[test]
    fn a_setting_that_is_off_or_unreadable_is_skipped_on_all_three_systems() {
        let file = an_existing_file();
        for platform in EVERY_PLATFORM {
            for setting in [None, Some(false)] {
                assert_eq!(
                    skipped(&[], setting, platform, Some(&file)),
                    Some(SkipReason::SettingNotOn),
                    "{platform:?} {setting:?}"
                );
            }
        }
    }

    #[test]
    fn a_development_build_and_no_gui_reach_the_facts() {
        let facts = gate_facts(true, false, &[], Some(true), Platform::Mac, None, true);
        assert_eq!(skip_reason(&facts), Some(SkipReason::DevBuild));
        let facts = gate_facts(false, true, &[], Some(true), Platform::Mac, None, true);
        assert_eq!(skip_reason(&facts), Some(SkipReason::NoGui));
    }

    // ---- The exit an update causes (99-06 Task 2): source pins in the style of `sidecar_absent_proof.rs`. ----

    /// `src` without its own `mod tests` and its comment lines, so neither can satisfy a pin.
    fn code(src: &str) -> String {
        let production = src
            .find("\n#[cfg(test)]\nmod tests")
            .map_or(src, |at| &src[..at]);
        production
            .lines()
            .filter(|line| !line.trim_start().starts_with("//"))
            .collect::<Vec<_>>()
            .join("\n")
    }

    /// The body of the top-level `fn` that starts at `signature`: up to the next column-0 `}`.
    fn fn_body<'a>(code: &'a str, signature: &str) -> &'a str {
        let start = code
            .find(signature)
            .unwrap_or_else(|| panic!("`{signature}` is not in the source"));
        let rest = &code[start..];
        &rest[..rest.find("\n}\n").unwrap_or(rest.len())]
    }

    fn main_rs() -> String {
        code(include_str!("main.rs"))
    }

    fn this_module() -> String {
        code(include_str!("app_update_native.rs"))
    }

    #[test]
    fn a_second_call_of_the_exit_entry_runs_no_exit_work() {
        let ran = AtomicBool::new(false);
        let mut drains = 0;
        for _ in 0..3 {
            if crate::first_exit(&ran) {
                drains += 1;
            }
        }
        assert_eq!(drains, 1);
    }

    #[test]
    fn handle_exit_claims_the_run_before_it_touches_anything() {
        let main = main_rs();
        let body = fn_body(&main, "fn handle_exit(");
        let guard = body
            .find("if !first_exit(&EXIT_WORK_RAN) {")
            .expect("handle_exit claims the run");
        let first_effect = body
            .find("steamsvc_mark_shutting_down()")
            .expect("the first effect of the exit");
        assert!(guard < first_effect);
    }

    #[test]
    fn the_windows_installer_hook_runs_the_exit_work_then_the_cleanup() {
        let main = main_rs();
        let body = fn_body(&main, "pub(crate) fn exit_work_before_installer(");
        let exit = body.find("handle_exit(None)").expect("the exit work");
        let cleanup = body
            .find("app.cleanup_before_exit()")
            .expect("the plugin's own cleanup, which our hook replaces");
        assert!(exit < cleanup);
        assert!(
            this_module()
                .contains(".on_before_exit(move || crate::exit_work_before_installer(&hook))"),
            "the updater builder takes the hook"
        );
    }

    #[test]
    fn main_presets_the_certificate_variables_before_it_starts_anything() {
        let main = main_rs();
        let body = fn_body(&main, "fn main() {");
        let preset = body
            .find("gamelib_core::child_env::preset_certificate_env();")
            .expect("main presets them");
        for starts_threads in [
            "install_crypto_provider()",
            "acquire_single_instance(",
            "tauri::Builder::default()",
        ] {
            let at = body.find(starts_threads).expect(starts_threads);
            assert!(preset < at, "{starts_threads}");
        }
    }

    #[test]
    fn the_updater_plugin_is_registered_in_rust_only() {
        assert!(main_rs().contains(".plugin(tauri_plugin_updater::Builder::new().build())"));
        let capability: Value = serde_json::from_str(include_str!("../capabilities/default.json"))
            .expect("the capability file is JSON");
        let granted = capability["permissions"]
            .as_array()
            .expect("a permission list");
        assert!(!granted.is_empty());
        for permission in granted {
            let name = permission
                .as_str()
                .or_else(|| permission["identifier"].as_str())
                .expect("a permission name");
            assert!(!name.starts_with("updater:"), "{name}");
        }
    }

    #[test]
    fn no_call_overrides_the_key_the_feed_or_the_version_comparison() {
        for source in [main_rs(), this_module()] {
            for call in [
                ".pubkey(",
                ".endpoints(",
                ".version_comparator(",
                ".default_version_comparator(",
                ".target(",
            ] {
                assert!(!source.contains(call), "{call}");
            }
        }
    }

    #[test]
    fn the_package_is_installed_from_one_place() {
        let module = this_module();
        assert_eq!(module.matches("self.0.install(").count(), 1);
        assert_eq!(module.matches("self.package.install(").count(), 1);
        assert!(!module.contains("download_and_install"));
    }

    #[test]
    fn the_check_comes_at_least_five_seconds_after_the_download_queue_resumes() {
        assert!(UPDATE_CHECK_DELAY >= STARTUP_DELAY + Duration::from_secs(5));
    }
}
