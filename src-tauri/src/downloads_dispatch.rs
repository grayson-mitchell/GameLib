//! The shell's side of the download manager (Phase 93, STO-04): the boot of the queue actor, the one slot for the process's
//! [`DownloadsHandle`], the once-per-boot startup trigger, the connectivity edges, the exit mark, the install observer, the
//! renderer's seven `downloads` channels and the sidecar's `downloads_*` `rustInvoke` arms.
//!
//! [`install`] boots the actor and fills [`HANDLE`]. Every hook here forwards to that handle and does nothing while the slot is
//! empty; a channel or an op answers not ready.
//!
//! Each body takes its slot, so the tests run on slots of their own: [`HANDLE`] is shared by every test of the binary.

use std::future::Future;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;

use gamelib_core::shutdown::Shutdown;
use gamelib_downloads::actor::spawn_actor;
use gamelib_downloads::handle::{Command, DownloadsHandle, QueueState};
use gamelib_downloads::ports::{CatalogSource, Clock, DownloadsCtx};
use gamelib_downloads::store::{DownloadStore, ROW_KEY};
use gamelib_engine::install_observer::InstallObserver;
use gamelib_i18n::Catalog;
use gamelib_store::json::Json;
use serde_json::{json, Value};

use crate::downloads_host::{ShellEmitter, ShellHost};
use crate::downloads_native;
use crate::downloads_runners::ShellRunner;
use crate::native_router::{self, NativeCtx, NativeFuture, SendPayload};

use crate::ipc_contract::{
    DownloadsEnqueueArgs, DownloadsInfoArgs, DownloadsIsRunningArgs, DownloadsMarkQuittingArgs,
};

pub(crate) type Slot = OnceLock<DownloadsHandle>;

/// The process's one handle.
static HANDLE: Slot = OnceLock::new();

/// Whether a `frontendReady` has been seen in this process. A renderer reload sends another one.
static STARTUP_LATCH: AtomicBool = AtomicBool::new(false);

/// The wait between the first `frontendReady` and the resume of the persisted queue (D-04), as the TypeScript's was.
const STARTUP_DELAY: Duration = Duration::from_secs(5);

/// The name the startup wait registers with the shutdown (what an exit-deadline line would print).
const STARTUP_REGISTRANT: &str = "downloads-startup";

/// How long `downloads_enqueue` waits for room in the actor's command channel. Well inside the sidecar's own bound for a
/// `rustInvoke` answer.
const ENQUEUE_BOUND: Duration = Duration::from_secs(2);

struct SystemClock;

impl Clock for SystemClock {
    fn now_ms(&self) -> u64 {
        now_ms()
    }
}

fn now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |since| {
            u64::try_from(since.as_millis()).unwrap_or(u64::MAX)
        })
}

/// The process's handle, or `None` until [`install`] has booted the actor.
pub(crate) fn handle() -> Option<&'static DownloadsHandle> {
    HANDLE.get()
}

/// Boots the process's download manager and registers the install observer (D-05, D-10, D-15). Called once from setup, after
/// the launch context the host and the emitter are built over, and long before the first `frontendReady`. Opens the one store
/// row and spawns the actor's task; it starts no download ([`on_frontend_ready`] does) and waits for nothing.
///
/// `false` when a manager is already running or a part of it could not be had. The queue's channels then answer not ready.
pub(crate) fn install(app: &tauri::AppHandle, user_data: &Path) -> bool {
    if HANDLE.get().is_some() {
        return false;
    }
    let Some(row) = gamelib_store::table::row_for_key(ROW_KEY) else {
        shell_eprintln!("[shell] downloads: the store table has no download-manager row");
        return false;
    };
    let Some(name) = row.name.as_deref() else {
        shell_eprintln!("[shell] downloads: the download-manager row has no file name");
        return false;
    };
    let path = user_data.join(&row.dir).join(format!("{name}.json"));
    let Ok(store) = crate::store_boot::host().open_row(row, path) else {
        shell_eprintln!("[shell] downloads: the download-manager store did not open");
        return false;
    };
    let (Some(host), Some(emitter)) = (ShellHost::installed(), ShellEmitter::installed()) else {
        shell_eprintln!("[shell] downloads: the launch context is not installed");
        return false;
    };
    let (app_root, asset_dir) = crate::steampoll_dispatch::app_root_and_asset_dir(app);
    let catalog = catalog_source(app_root.join(asset_dir).join("locales"), || {
        gamelib_steampoll::profile::SidecarProfile::current().and_then(|profile| profile.language())
    });
    let ctx = DownloadsCtx {
        runner: Arc::new(ShellRunner::new()),
        host: Arc::new(host),
        emitter: Arc::new(emitter),
        clock: Arc::new(SystemClock),
        catalog,
        shutdown: gamelib_core::shutdown::global().clone(),
    };
    // `spawn_actor` spawns on the current tokio runtime, and setup runs outside one.
    let handle = tauri::async_runtime::block_on(async move {
        spawn_actor(ctx, DownloadStore::new(store), QueueState::Idle)
    });
    if HANDLE.set(handle).is_err() {
        return false;
    }
    if !gamelib_engine::install_observer::set(install_observer()) {
        shell_eprintln!("[shell] downloads: an install observer was already set");
    }
    // What the GOG boot found due before there was a queue to give it to (93-18). After the observer, so its run is observed.
    if let Some(handle) = HANDLE.get() {
        crate::gog_dispatch::release_held_redist(handle);
    }
    true
}

/// The queue's catalogue source: the catalogue in the language `language` answers at each call (`en` for none), loaded from
/// `locales_dir` and reloaded only when that language has changed.
fn catalog_source(
    locales_dir: std::path::PathBuf,
    language: impl Fn() -> Option<String> + Send + Sync + 'static,
) -> CatalogSource {
    let cache: Mutex<Option<(String, Arc<Catalog>)>> = Mutex::new(None);
    Arc::new(move || {
        let language = language().unwrap_or_else(|| "en".to_owned());
        let mut cache = cache.lock().unwrap_or_else(|e| e.into_inner());
        if let Some((cached, catalog)) = cache.as_ref() {
            if *cached == language {
                return Arc::clone(catalog);
            }
        }
        let catalog = Arc::new(Catalog::load(&locales_dir, &language));
        *cache = Some((language, Arc::clone(&catalog)));
        catalog
    })
}

/// Waits `delay`, then asks the actor to resume the persisted queue. An exit that begins first ends it with nothing sent.
///
/// The registrant is held only for the wait (T-93-13). The send after it is raced against the same token, so a full channel
/// delays the command instead of losing it and cannot outlive an exit.
async fn startup_after(slot: &'static Slot, shutdown: Shutdown, delay: Duration) {
    let token = shutdown.token();
    let registrant = shutdown.register(STARTUP_REGISTRANT);
    let waited = tokio::select! {
        biased;
        _ = token.cancelled() => false,
        _ = tokio::time::sleep(delay) => true,
    };
    drop(registrant);
    if !waited {
        return;
    }
    let Some(handle) = slot.get() else {
        return;
    };
    tokio::select! {
        biased;
        _ = token.cancelled() => {}
        sent = handle.send(Command::Startup) => {
            if sent.is_err() {
                shell_eprintln!("[shell] downloads: the startup resume found no actor");
            }
        }
    }
}

/// [`on_frontend_ready`] over its latch, slot, shutdown and runtime.
fn on_frontend_ready_in<F>(
    latch: &AtomicBool,
    slot: &'static Slot,
    shutdown: &Shutdown,
    spawn: impl FnOnce(std::pin::Pin<Box<dyn Future<Output = ()> + Send>>) -> F,
) -> Option<F> {
    if latch.swap(true, Ordering::SeqCst) {
        return None;
    }
    Some(spawn(Box::pin(startup_after(
        slot,
        shutdown.clone(),
        STARTUP_DELAY,
    ))))
}

/// The relay saw the renderer's `frontendReady` (which still goes on to the sidecar). The first one in this process starts
/// the startup wait on the shell's runtime and returns at once; a later one does nothing.
pub(crate) fn on_frontend_ready() {
    drop(on_frontend_ready_in(
        &STARTUP_LATCH,
        &HANDLE,
        gamelib_core::shutdown::global(),
        tauri::async_runtime::spawn,
    ));
}

/// What a connectivity report means to the queue: `Some(false)` for online to offline, `Some(true)` for offline to online,
/// `None` for a report that changed nothing.
fn online_change(was_online: bool, is_online: bool) -> Option<bool> {
    (was_online != is_online).then_some(is_online)
}

fn on_online_changed_in(slot: &Slot, was_online: bool, is_online: bool) {
    let Some(online) = online_change(was_online, is_online) else {
        return;
    };
    let Some(handle) = slot.get() else {
        return;
    };
    if handle.try_send(Command::Online(online)).is_err() {
        shell_eprintln!("[shell] downloads: a connectivity change was not delivered");
    }
}

/// The `engine_set_online` arm calls this with the state before and after the monitor's report. Both edges reach the queue: it
/// pauses on one and resumes on the other. Never waits.
pub(crate) fn on_online_changed(was_online: bool, is_online: bool) {
    on_online_changed_in(&HANDLE, was_online, is_online);
}

/// Tells the queue the app is quitting (D-02), so a run that the exit kills is not settled as a failure. The exit path calls
/// this before any drain or cancel: [`DownloadsHandle::mark_quitting`] stores its flag before it returns and never waits, even
/// with the command channel full. With no handle it does nothing.
pub(crate) fn mark_quitting() {
    mark_quitting_in(&HANDLE);
}

/// The install observer over the queue (D-05, D-17): every progress update and wait on the user becomes a command for the
/// actor. It is called inline from runner output loops and from a `Drop`, so it only hands off: a command the channel has no
/// room for is dropped, and the first drop is logged.
pub(crate) struct ShellInstallObserver {
    slot: &'static Slot,
    drop_logged: AtomicBool,
}

impl ShellInstallObserver {
    fn over(slot: &'static Slot) -> ShellInstallObserver {
        ShellInstallObserver {
            slot,
            drop_logged: AtomicBool::new(false),
        }
    }

    fn forward(&self, command: impl FnOnce() -> Command) {
        let Some(handle) = self.slot.get() else {
            return;
        };
        let command = command();
        // Progress stops short of a full channel, so it cannot crowd out the end of a wait on the user.
        let sent = if matches!(command, Command::Progress { .. }) {
            handle.try_send_progress(command)
        } else {
            handle.try_send(command)
        };
        if sent.is_err() && !self.drop_logged.swap(true, Ordering::Relaxed) {
            shell_eprintln!("[shell] downloads: an install event was dropped");
        }
    }
}

impl InstallObserver for ShellInstallObserver {
    fn progress(&self, app_name: &str, payload: &Value) {
        self.forward(|| Command::Progress {
            app: app_name.to_string(),
            payload: Json::from(payload.clone()),
        });
    }

    fn awaiting_user(&self, app_name: &str, awaiting: bool) {
        self.forward(|| Command::AwaitingUser {
            app: app_name.to_string(),
            value: awaiting,
        });
    }
}

/// The observer over the process's handle, for `gamelib_engine::install_observer::set`.
pub(crate) fn install_observer() -> Arc<dyn InstallObserver> {
    Arc::new(ShellInstallObserver::over(&HANDLE))
}

/// The sidecar's stdout ended. Nothing restarts it in this process (the dead-sidecar dialog offers Restart or Quit, both of
/// which end the process), and the hooks that follow this call cancel Steam runs the queue may be waiting on. Marking the quit
/// first keeps those runs in the persisted queue, to be resumed by the next launch, instead of recording them as cancelled.
pub(crate) fn on_sidecar_eof() {
    mark_quitting();
}

fn not_ready(op: &str) -> String {
    [op, ":not-ready"].concat()
}

/// Whether `element` may be queued for the sidecar: a valid [`downloads_native::valid_queue_element`], or the GOG
/// redistributables element with the empty game info it is built with when the library has no entry for it.
fn acceptable_element(element: &Value) -> bool {
    if downloads_native::valid_queue_element(element) {
        return true;
    }
    let at = |pointer: &str| element.pointer(pointer);
    let redist = at("/params/appName").and_then(Value::as_str) == Some("gog-redist")
        && at("/params/runner").and_then(Value::as_str) == Some("gog")
        && at("/params/gameInfo") == Some(&json!({}));
    if !redist {
        return false;
    }
    let mut probe = element.clone();
    probe["params"]["gameInfo"] = json!({
        "runner": "gog",
        "app_name": "gog-redist",
        "art_cover": "",
        "art_square": "",
        "install": {},
        "is_installed": false,
        "title": "",
        "canRunOffline": true,
    });
    downloads_native::valid_queue_element(&probe)
}

pub(crate) fn enqueue_in(slot: &Slot, args: &[Value]) -> Result<Value, String> {
    let decoded = DownloadsEnqueueArgs::from_args(args)?;
    let op = "downloads_enqueue";
    if args.len() != 1 || !acceptable_element(&decoded.element) {
        shell_eprintln!("[shell] rustInvoke rejected: {op}");
        return Err([op, ":bad-args"].concat());
    }
    let handle = slot.get().ok_or_else(|| not_ready(op))?;
    let element = Json::from(decoded.element.clone());
    // A `rustInvoke` arm runs on a worker thread of its own, so it can drive the runtime.
    let sent = tauri::async_runtime::block_on(async {
        tokio::time::timeout(ENQUEUE_BOUND, handle.enqueue(element)).await
    });
    match sent {
        Ok(Ok(())) => {
            downloads_native::note_queued_update(&decoded.element);
            Ok(Value::Null)
        }
        Ok(Err(_)) => Err([op, ":closed"].concat()),
        Err(_) => Err([op, ":busy"].concat()),
    }
}

fn info_in(slot: &Slot, args: &[Value]) -> Result<Value, String> {
    DownloadsInfoArgs::from_args(args)?;
    let handle = slot.get().ok_or_else(|| not_ready("downloads_info"))?;
    Ok(info_of(handle))
}

fn info_of(handle: &DownloadsHandle) -> Value {
    let snapshot = handle.snapshot();
    let values = |list: &[Json]| list.iter().map(Json::to_value).collect::<Vec<_>>();
    json!({
        "elements": values(&snapshot.elements),
        "finished": values(&snapshot.finished),
        "state": snapshot.state.as_str(),
    })
}

fn is_running_in(slot: &Slot, args: &[Value]) -> Result<Value, String> {
    DownloadsIsRunningArgs::from_args(args)?;
    let handle = slot
        .get()
        .ok_or_else(|| not_ready("downloads_is_running"))?;
    Ok(Value::Bool(handle.is_running()))
}

fn mark_quitting_in(slot: &Slot) -> bool {
    let Some(handle) = slot.get() else {
        return false;
    };
    handle.mark_quitting();
    true
}

fn rpc_mark_quitting_in(slot: &Slot, args: &[Value]) -> Result<Value, String> {
    DownloadsMarkQuittingArgs::from_args(args)?;
    if !mark_quitting_in(slot) {
        return Err(not_ready("downloads_mark_quitting"));
    }
    Ok(Value::Null)
}

/// The `downloads_enqueue` `rustInvoke` arm: hands one queue element to the actor, waiting at most [`ENQUEUE_BOUND`] for room.
pub(crate) fn rpc_downloads_enqueue(args: &[Value]) -> Result<Value, String> {
    enqueue_in(&HANDLE, args)
}

/// The `downloads_info` `rustInvoke` arm: the last published `{ elements, finished, state }`, without waiting on the actor.
pub(crate) fn rpc_downloads_info(args: &[Value]) -> Result<Value, String> {
    info_in(&HANDLE, args)
}

/// The `downloads_is_running` `rustInvoke` arm: whether the last published state is `running`.
pub(crate) fn rpc_downloads_is_running(args: &[Value]) -> Result<Value, String> {
    is_running_in(&HANDLE, args)
}

/// The `downloads_mark_quitting` `rustInvoke` arm. The flag is stored before this answers.
pub(crate) fn rpc_downloads_mark_quitting(args: &[Value]) -> Result<Value, String> {
    rpc_mark_quitting_in(&HANDLE, args)
}

/// One of the renderer's four queue controls, decoded and carried to the `downloads` slice's FIFO worker.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum QueueSend {
    Remove(String),
    Pause,
    Resume,
    Cancel {
        remove_downloaded: bool,
        app_name: String,
        runner: String,
    },
}

pub(crate) fn parse_remove(args: &[Value]) -> Result<SendPayload, &'static str> {
    match args {
        [Value::String(app_name)] if !app_name.is_empty() && app_name.chars().count() <= 256 => {
            Ok(SendPayload::Downloads(QueueSend::Remove(app_name.clone())))
        }
        _ => Err("invalid_type"),
    }
}

pub(crate) fn parse_pause(args: &[Value]) -> Result<SendPayload, &'static str> {
    match args {
        [] => Ok(SendPayload::Downloads(QueueSend::Pause)),
        _ => Err("too_big"),
    }
}

pub(crate) fn parse_resume(args: &[Value]) -> Result<SendPayload, &'static str> {
    match args {
        [] => Ok(SendPayload::Downloads(QueueSend::Resume)),
        _ => Err("too_big"),
    }
}

pub(crate) fn parse_cancel(args: &[Value]) -> Result<SendPayload, &'static str> {
    match args {
        [Value::Bool(remove_downloaded), Value::String(app_name), Value::String(runner)]
            if !app_name.is_empty()
                && app_name.chars().count() <= 256
                && matches!(
                    runner.as_str(),
                    "legendary" | "gog" | "sideload" | "nile" | "steam"
                ) =>
        {
            Ok(SendPayload::Downloads(QueueSend::Cancel {
                remove_downloaded: *remove_downloaded,
                app_name: app_name.clone(),
                runner: runner.clone(),
            }))
        }
        _ => Err("invalid_type"),
    }
}

fn run_send_in(slot: &Slot, send: QueueSend) -> Result<(), String> {
    let handle = slot.get().ok_or_else(|| not_ready("downloads"))?;
    let command = match send {
        QueueSend::Remove(app_name) => Command::Remove { app_name },
        QueueSend::Pause => Command::Pause,
        QueueSend::Resume => Command::Resume,
        QueueSend::Cancel {
            remove_downloaded,
            app_name,
            runner,
        } => Command::Cancel {
            app_name,
            runner,
            remove_downloaded,
        },
    };
    let sent = tauri::async_runtime::block_on(async {
        tokio::time::timeout(ENQUEUE_BOUND, handle.send(command)).await
    });
    match sent {
        Ok(Ok(())) => Ok(()),
        Ok(Err(_)) => Err("downloads:closed".to_owned()),
        Err(_) => Err("downloads:busy".to_owned()),
    }
}

/// Runs one queue control on the slice's worker thread, waiting at most [`ENQUEUE_BOUND`] for room in the command channel.
pub(crate) fn run_send(send: QueueSend) -> Result<(), String> {
    run_send_in(&HANDLE, send)
}

/// Which of the two enqueueing channels a call came on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Enqueueing {
    Install,
    Update,
}

/// The queue element of one validated call: queued at `now_ms`, not started. An update's `path` and `platformToInstall` are the
/// installed game's, and are absent when it records none.
fn queued_element(kind: Enqueueing, mut params: Value, now_ms: u64) -> Value {
    let name = match kind {
        Enqueueing::Install => "install",
        Enqueueing::Update => {
            for (key, from) in [
                ("path", "/gameInfo/install/install_path"),
                ("platformToInstall", "/gameInfo/install/platform"),
            ] {
                let installed = params.pointer(from).cloned();
                if let Some(object) = params.as_object_mut() {
                    match installed {
                        Some(value) => {
                            object.insert(key.to_owned(), value);
                        }
                        None => {
                            object.remove(key);
                        }
                    }
                }
            }
            "update"
        }
    };
    json!({
        "type": name,
        "params": params,
        "addToQueueTime": now_ms,
        "startTime": 0,
        "endTime": 0,
    })
}

/// The body of the native `install` and `updateGame` handlers: validates, builds the element and hands it to the actor. It
/// answers once the element is queued, not once the game is installed.
async fn enqueue_call(
    slot: &'static Slot,
    kind: Enqueueing,
    args: Vec<Value>,
) -> Result<Value, String> {
    let (channel, valid) = match kind {
        Enqueueing::Install => ("install", downloads_native::valid_install_args(&args)),
        Enqueueing::Update => ("updateGame", downloads_native::valid_update_args(&args)),
    };
    if !valid {
        shell_eprintln!("[shell] native invoke rejected: {channel}");
        return Err(native_router::invalid_args(
            channel,
            &["0"],
            &["invalid_args"],
        ));
    }
    let handle = slot.get().ok_or_else(|| not_ready(channel))?;
    let Some(params) = args.into_iter().next() else {
        return Err(native_router::invalid_args(channel, &[], &["too_small"]));
    };
    let queued = queued_element(kind, params, now_ms());
    let element = Json::from(queued.clone());
    match tokio::time::timeout(ENQUEUE_BOUND, handle.enqueue(element)).await {
        Ok(Ok(())) => {
            downloads_native::note_queued_update(&queued);
            Ok(Value::Null)
        }
        Ok(Err(_)) => Err([channel, ":closed"].concat()),
        Err(_) => Err([channel, ":busy"].concat()),
    }
}

/// The native `install` handler.
pub(crate) fn install_game(_ctx: Arc<NativeCtx>, args: Vec<Value>) -> NativeFuture {
    Box::pin(enqueue_call(&HANDLE, Enqueueing::Install, args))
}

/// The native `updateGame` handler.
pub(crate) fn update_game(_ctx: Arc<NativeCtx>, args: Vec<Value>) -> NativeFuture {
    Box::pin(enqueue_call(&HANDLE, Enqueueing::Update, args))
}

fn queue_information_in(slot: &Slot, args: &[Value]) -> Result<Value, String> {
    let channel = "getDMQueueInformation";
    if !args.is_empty() {
        return Err(native_router::invalid_args(channel, &[], &["too_big"]));
    }
    let handle = slot.get().ok_or_else(|| not_ready(channel))?;
    Ok(info_of(handle))
}

/// The native `getDMQueueInformation` handler: the last published queue and state with the persisted history.
pub(crate) fn get_dm_queue_information(_ctx: Arc<NativeCtx>, args: Vec<Value>) -> NativeFuture {
    Box::pin(async move { queue_information_in(&HANDLE, &args) })
}

#[cfg(test)]
mod tests {
    use super::*;
    use gamelib_downloads::handle::{ActorEnds, QueueSnapshot};

    fn filled(capacity: usize) -> (&'static Slot, ActorEnds) {
        let slot: &'static Slot = Box::leak(Box::new(Slot::new()));
        let (handle, ends) = DownloadsHandle::channel(capacity, QueueSnapshot::default());
        assert!(slot.set(handle).is_ok());
        (slot, ends)
    }

    /// The queue's notices are in the language of the moment, as the TypeScript's were (93 review WR-06).
    #[test]
    fn the_queues_catalog_follows_a_language_changed_while_running() {
        let locales = Path::new(env!("CARGO_MANIFEST_DIR")).join("../public/locales");
        let german: Value = serde_json::from_str(
            &std::fs::read_to_string(locales.join("de/translation.json")).unwrap(),
        )
        .unwrap();
        let german = german["notify"]["install"]["paused"].as_str().unwrap();
        assert_ne!(german, "Installation Paused");

        let language: Arc<Mutex<Option<String>>> = Arc::default();
        let setting = Arc::clone(&language);
        let catalog = catalog_source(locales, move || setting.lock().unwrap().clone());
        let finished = || {
            catalog().t_unescaped(
                "notify.install.paused",
                "the default",
                &serde_json::Map::new(),
            )
        };

        assert_eq!(finished(), "Installation Paused");
        let first = catalog();
        assert!(
            Arc::ptr_eq(&first, &catalog()),
            "loaded again for no change"
        );

        *language.lock().unwrap() = Some("de".to_owned());
        assert_eq!(finished(), german);
        *language.lock().unwrap() = Some("en".to_owned());
        assert_eq!(finished(), "Installation Paused");
    }

    fn drain(ends: &mut ActorEnds) -> Vec<Command> {
        std::iter::from_fn(|| ends.commands.try_recv().ok()).collect()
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

    #[test]
    fn two_frontend_ready_calls_send_one_startup_five_seconds_after_the_first() {
        run_paused(async {
            let (slot, mut ends) = filled(8);
            let latch = AtomicBool::new(false);
            let shutdown = Shutdown::new();

            let first = on_frontend_ready_in(&latch, slot, &shutdown, tokio::spawn);
            assert!(first.is_some());
            settle().await;
            tokio::time::advance(Duration::from_secs(3)).await;
            assert!(
                on_frontend_ready_in(&latch, slot, &shutdown, tokio::spawn).is_none(),
                "a second frontendReady starts no second timer"
            );

            tokio::time::advance(Duration::from_millis(1900)).await;
            settle().await;
            assert!(drain(&mut ends).is_empty(), "nothing before 5 s");

            tokio::time::advance(Duration::from_millis(200)).await;
            first.unwrap().await.expect("the timer task ended");
            assert_eq!(drain(&mut ends), vec![Command::Startup]);

            tokio::time::advance(Duration::from_secs(60)).await;
            settle().await;
            assert!(drain(&mut ends).is_empty(), "and nothing after it");
        });
    }

    #[test]
    fn a_shutdown_before_the_five_seconds_sends_no_startup() {
        run_paused(async {
            let (slot, mut ends) = filled(8);
            let shutdown = Shutdown::new();
            let task = tokio::spawn(startup_after(slot, shutdown.clone(), STARTUP_DELAY));
            settle().await;
            tokio::time::advance(Duration::from_secs(2)).await;
            shutdown.token().cancel();
            task.await.expect("the timer task ended");
            tokio::time::advance(Duration::from_secs(10)).await;
            assert!(drain(&mut ends).is_empty());
        });
    }

    #[test]
    fn the_registrant_is_held_only_while_the_timer_waits() {
        run_paused(async {
            // A full channel: the send after the wait is still pending when the registrant is looked at.
            let (slot, mut ends) = filled(1);
            slot.get().unwrap().try_send(Command::Pause).unwrap();
            let shutdown = Shutdown::new();
            let task = tokio::spawn(startup_after(slot, shutdown.clone(), STARTUP_DELAY));
            settle().await;
            tokio::time::advance(STARTUP_DELAY + Duration::from_millis(10)).await;
            settle().await;
            assert!(!task.is_finished(), "the send waits for room");
            assert!(shutdown.drain(Duration::ZERO).is_empty(), "no registrant");
            task.await.expect("the cancel ended the send");
            assert_eq!(drain(&mut ends), vec![Command::Pause]);
        });
    }

    #[test]
    fn a_timer_over_an_empty_slot_ends_quietly() {
        run_paused(async {
            let slot: &'static Slot = Box::leak(Box::new(Slot::new()));
            startup_after(slot, Shutdown::new(), Duration::from_millis(1)).await;
        });
    }

    #[test]
    fn online_change_names_both_edges_and_nothing_else() {
        assert_eq!(online_change(true, false), Some(false));
        assert_eq!(online_change(false, true), Some(true));
        assert_eq!(online_change(true, true), None);
        assert_eq!(online_change(false, false), None);
    }

    #[test]
    fn each_connectivity_edge_reaches_the_actor() {
        let (slot, mut ends) = filled(8);
        on_online_changed_in(slot, true, false);
        on_online_changed_in(slot, false, false);
        on_online_changed_in(slot, false, true);
        on_online_changed_in(slot, true, true);
        assert_eq!(
            drain(&mut ends),
            vec![Command::Online(false), Command::Online(true)]
        );
        on_online_changed_in(&Slot::new(), true, false);
    }

    #[test]
    fn mark_quitting_is_set_on_return_with_a_full_channel() {
        let (slot, mut ends) = filled(1);
        let handle = slot.get().unwrap();
        handle.try_send(Command::Pause).unwrap();
        assert!(!handle.is_quitting());
        // No runtime and nobody draining: a call that waited for room would hang here.
        assert!(mark_quitting_in(slot));
        assert!(handle.is_quitting());
        assert_eq!(drain(&mut ends), vec![Command::Pause]);
    }

    #[test]
    fn mark_quitting_with_no_handle_is_a_no_op() {
        assert!(!mark_quitting_in(&Slot::new()));
    }

    #[test]
    fn the_mark_quitting_arm_sets_the_flag_before_it_answers() {
        let (slot, ends) = filled(1);
        slot.get().unwrap().try_send(Command::Pause).unwrap();
        assert_eq!(rpc_mark_quitting_in(slot, &[]).unwrap(), Value::Null);
        assert!(ends.quitting.load(Ordering::SeqCst));
    }

    #[test]
    fn the_exit_marks_the_queue_before_any_drain() {
        let main = include_str!("main.rs");
        let body = &main[main.find("\nfn handle_exit(").expect("handle_exit")..];
        let steam = body.find("\n    steamsvc_mark_shutting_down();").unwrap();
        let mark = body
            .find("\n    downloads_dispatch::mark_quitting();")
            .unwrap();
        let drains = body.find("let drains: Vec<Drain>").unwrap();
        assert!(steam < mark && mark < drains);
    }

    #[test]
    fn the_observer_hands_each_event_to_the_actor() {
        let (slot, mut ends) = filled(8);
        let observer = ShellInstallObserver::over(slot);
        let payload = json!({"appName": "a", "progress": {"percent": 12.5}});
        observer.progress("a", &payload);
        observer.awaiting_user("a", true);
        observer.awaiting_user("a", false);
        assert_eq!(
            drain(&mut ends),
            vec![
                Command::Progress {
                    app: "a".to_string(),
                    payload: Json::from(payload)
                },
                Command::AwaitingUser {
                    app: "a".to_string(),
                    value: true
                },
                Command::AwaitingUser {
                    app: "a".to_string(),
                    value: false
                },
            ]
        );
    }

    #[test]
    fn the_observer_drops_on_a_full_channel_without_waiting() {
        let (slot, mut ends) = filled(1);
        let observer = ShellInstallObserver::over(slot);
        observer.awaiting_user("a", true);
        assert!(!observer.drop_logged.load(Ordering::Relaxed));
        observer.awaiting_user("a", false);
        assert!(observer.drop_logged.load(Ordering::Relaxed));
        assert_eq!(drain(&mut ends).len(), 1);
    }

    #[test]
    fn the_observer_over_an_empty_slot_does_nothing() {
        let slot: &'static Slot = Box::leak(Box::new(Slot::new()));
        let observer = ShellInstallObserver::over(slot);
        observer.progress("a", &json!({}));
        observer.awaiting_user("a", true);
        assert!(!observer.drop_logged.load(Ordering::Relaxed));
    }

    fn params() -> Value {
        json!({
            "appName": "a",
            "runner": "gog",
            "path": "/games",
            "platformToInstall": "windows",
            "gameInfo": {
                "runner": "gog",
                "app_name": "a",
                "art_cover": "",
                "art_square": "",
                "install": {"install_path": "/games/a", "platform": "osx"},
                "is_installed": true,
                "title": "A",
                "canRunOffline": true,
            },
        })
    }

    fn element() -> Value {
        json!({
            "type": "install",
            "params": params(),
            "addToQueueTime": 1,
            "startTime": 0,
            "endTime": 0,
        })
    }

    #[test]
    fn each_arm_answers_not_ready_with_no_handle() {
        let slot = Slot::new();
        assert_eq!(
            enqueue_in(&slot, &[element()]).unwrap_err(),
            "downloads_enqueue:not-ready"
        );
        assert_eq!(info_in(&slot, &[]).unwrap_err(), "downloads_info:not-ready");
        assert_eq!(
            is_running_in(&slot, &[]).unwrap_err(),
            "downloads_is_running:not-ready"
        );
        assert_eq!(
            rpc_mark_quitting_in(&slot, &[]).unwrap_err(),
            "downloads_mark_quitting:not-ready"
        );
    }

    #[test]
    fn enqueue_hands_the_element_to_the_actor() {
        let (slot, mut ends) = filled(4);
        let element = element();
        assert_eq!(enqueue_in(slot, std::slice::from_ref(&element)).unwrap(), Value::Null);
        assert_eq!(
            drain(&mut ends),
            vec![Command::Enqueue {
                element: Json::from(element)
            }]
        );
    }

    #[test]
    fn enqueue_refuses_what_is_not_one_object() {
        let (slot, mut ends) = filled(4);
        for args in [
            vec![],
            vec![json!("a")],
            vec![json!(null)],
            vec![json!({}), json!({})],
        ] {
            assert_eq!(
                enqueue_in(slot, &args).unwrap_err(),
                "downloads_enqueue:bad-args"
            );
        }
        assert!(drain(&mut ends).is_empty());
    }

    #[test]
    fn enqueue_on_a_closed_channel_answers_closed() {
        let (slot, ends) = filled(4);
        drop(ends);
        assert_eq!(
            enqueue_in(slot, &[element()]).unwrap_err(),
            "downloads_enqueue:closed"
        );
    }

    #[test]
    fn enqueue_refuses_what_is_not_a_queue_element() {
        let (slot, mut ends) = filled(4);
        let mut unknown = element();
        unknown["params"]["shell"] = json!("x");
        let mut untyped = element();
        untyped.as_object_mut().unwrap().remove("type");
        let mut mismatched_install = element();
        mismatched_install["params"]["runner"] = json!("nile");
        let mut mismatched_update = mismatched_install.clone();
        mismatched_update["type"] = json!("update");
        for bad in [
            json!({}),
            unknown,
            untyped,
            mismatched_install,
            mismatched_update,
        ] {
            assert_eq!(
                enqueue_in(slot, &[bad]).unwrap_err(),
                "downloads_enqueue:bad-args"
            );
        }
        assert!(drain(&mut ends).is_empty());
    }

    #[test]
    fn the_redist_element_may_carry_an_empty_game_info() {
        let mut redist = element();
        redist["type"] = json!("update");
        redist["params"]["appName"] = json!("gog-redist");
        redist["params"]["gameInfo"] = json!({});
        assert!(acceptable_element(&redist));
        let mut other = redist.clone();
        other["params"]["appName"] = json!("a");
        assert!(!acceptable_element(&other));
        redist["params"]["shell"] = json!("x");
        assert!(!acceptable_element(&redist));
    }

    fn call(slot: &'static Slot, kind: Enqueueing, args: Vec<Value>) -> Result<Value, String> {
        tokio::runtime::Builder::new_current_thread()
            .enable_time()
            .build()
            .expect("a runtime")
            .block_on(enqueue_call(slot, kind, args))
    }

    fn only_element(ends: &mut ActorEnds) -> Value {
        match drain(ends).as_slice() {
            [Command::Enqueue { element }] => element.to_value(),
            other => panic!("expected one enqueue, got {other:?}"),
        }
    }

    #[test]
    fn install_queues_its_params_at_the_clocks_time() {
        let (slot, mut ends) = filled(4);
        let before = now_ms();
        assert_eq!(
            call(slot, Enqueueing::Install, vec![params()]).unwrap(),
            Value::Null
        );
        let mut element = only_element(&mut ends);
        let queued_at = element["addToQueueTime"].as_u64().unwrap();
        assert!(before <= queued_at && queued_at <= now_ms());
        element["addToQueueTime"] = json!(1);
        assert_eq!(element, self::element());
    }

    #[test]
    fn update_takes_path_and_platform_from_the_installed_game() {
        let (slot, mut ends) = filled(4);
        call(slot, Enqueueing::Update, vec![params()]).unwrap();
        let element = only_element(&mut ends);
        assert_eq!(element["type"], "update");
        assert_eq!(element["params"]["path"], "/games/a");
        assert_eq!(element["params"]["platformToInstall"], "osx");

        let mut bare = params();
        bare["gameInfo"]["install"] = json!({});
        call(slot, Enqueueing::Update, vec![bare]).unwrap();
        let element = only_element(&mut ends);
        assert!(element["params"].get("path").is_none());
        assert!(element["params"].get("platformToInstall").is_none());
    }

    #[test]
    fn an_attended_steam_update_clears_the_auto_update_attempt_on_both_paths() {
        // Ids of this test's own: the attempt map is the process's.
        let attempts = crate::updates_native::session_attempts();
        let (slot, _ends) = filled(4);
        let steam = |app: &str| {
            let mut params = params();
            params["appName"] = json!(app);
            params["runner"] = json!("steam");
            params["gameInfo"]["runner"] = json!("steam");
            attempts.note(app, Some("123"));
            params
        };
        // The renderer's `updateGame`.
        call(slot, Enqueueing::Update, vec![steam("93101")]).unwrap();
        assert!(!attempts.was_attempted("93101", Some("123")));
        // The `downloads_enqueue` arm: the launch prompt's update is attended, the auto-update's is not.
        for (app, unattended) in [("93102", false), ("93103", true)] {
            let mut queued = self::element();
            queued["type"] = json!("update");
            queued["params"] = steam(app);
            queued["params"]["unattended"] = json!(unattended);
            enqueue_in(slot, &[queued]).unwrap();
            assert_eq!(
                attempts.was_attempted(app, Some("123")),
                unattended,
                "{app}"
            );
        }
    }

    #[test]
    fn an_invalid_install_or_update_queues_nothing() {
        let (slot, mut ends) = filled(4);
        let mut unknown = params();
        unknown["shell"] = json!("x");
        for kind in [Enqueueing::Install, Enqueueing::Update] {
            let error = call(slot, kind, vec![unknown.clone()]).unwrap_err();
            assert!(error.contains("IPC_INVALID_ARGS"), "{error}");
            assert!(!error.contains("shell"), "no argument text");
        }
        let mut mismatch = params();
        mismatch["runner"] = json!("nile");
        for kind in [Enqueueing::Install, Enqueueing::Update] {
            let error = call(slot, kind, vec![mismatch.clone()]).unwrap_err();
            assert!(error.contains("IPC_INVALID_ARGS"), "{error}");
            assert!(!error.contains("nile"), "no argument text");
        }
        assert!(drain(&mut ends).is_empty());
    }

    #[test]
    fn each_queue_control_reaches_the_actor_as_its_command() {
        let (slot, mut ends) = filled(8);
        for (parse, args) in [
            (
                parse_remove as fn(&[Value]) -> Result<SendPayload, &'static str>,
                vec![json!("a")],
            ),
            (parse_pause, vec![]),
            (parse_resume, vec![]),
            (parse_cancel, vec![json!(true), json!("a"), json!("gog")]),
        ] {
            let Ok(SendPayload::Downloads(send)) = parse(&args) else {
                panic!("{args:?} was refused");
            };
            run_send_in(slot, send).unwrap();
        }
        assert_eq!(
            drain(&mut ends),
            vec![
                Command::Remove {
                    app_name: "a".to_string()
                },
                Command::Pause,
                Command::Resume,
                Command::Cancel {
                    app_name: "a".to_string(),
                    runner: "gog".to_string(),
                    remove_downloaded: true
                },
            ]
        );
    }

    #[test]
    fn a_queue_control_with_bad_arguments_is_refused() {
        assert!(parse_remove(&[]).is_err());
        assert!(parse_remove(&[json!("")]).is_err());
        assert!(parse_remove(&[json!("a".repeat(257))]).is_err());
        assert!(parse_remove(&[json!(1)]).is_err());
        assert!(parse_pause(&[json!(1)]).is_err());
        assert!(parse_resume(&[json!(null)]).is_err());
        assert!(parse_cancel(&[]).is_err());
        assert!(parse_cancel(&[json!("true")]).is_err());
        assert!(parse_cancel(&[json!(true), json!(true)]).is_err());
        // A cancel that does not name the download the user was asked about is no cancel.
        assert!(parse_cancel(&[json!(true)]).is_err());
        assert!(parse_cancel(&[json!(true), json!("a")]).is_err());
        assert!(parse_cancel(&[json!(true), json!(""), json!("gog")]).is_err());
        assert!(parse_cancel(&[json!(true), json!("a"), json!("zoom")]).is_err());
    }

    #[test]
    fn a_queue_control_with_no_actor_is_an_error() {
        assert!(run_send_in(&Slot::new(), QueueSend::Pause).is_err());
    }

    #[test]
    fn queue_information_is_the_published_snapshot() {
        let (slot, ends) = filled(4);
        ends.snapshots.send_replace(QueueSnapshot {
            elements: vec![Json::from(json!({"type": "install"}))],
            finished: vec![],
            state: QueueState::Paused,
        });
        assert_eq!(
            queue_information_in(slot, &[]).unwrap(),
            json!({"elements": [{"type": "install"}], "finished": [], "state": "paused"})
        );
        assert!(queue_information_in(slot, &[json!(1)])
            .unwrap_err()
            .contains("IPC_INVALID_ARGS"));
    }

    #[test]
    fn the_sidecars_eof_marks_the_quit_before_any_run_is_cancelled() {
        let sidecar = include_str!("sidecar.rs");
        let mark = sidecar
            .find("\n        crate::downloads_dispatch::on_sidecar_eof();")
            .expect("the mark");
        let first_cancel = sidecar
            .find("\n        on_sidecar_eof_cancel_jobs();")
            .expect("the first cancel hook");
        assert!(mark < first_cancel);
    }

    #[test]
    fn info_and_is_running_read_the_published_snapshot() {
        let (slot, ends) = filled(4);
        assert_eq!(
            info_in(slot, &[]).unwrap(),
            json!({"elements": [], "finished": [], "state": "idle"})
        );
        assert_eq!(is_running_in(slot, &[]).unwrap(), json!(false));
        ends.snapshots.send_replace(QueueSnapshot {
            elements: vec![Json::from(json!({"type": "install"}))],
            finished: vec![Json::from(json!({"status": "done"}))],
            state: QueueState::Running,
        });
        assert_eq!(
            info_in(slot, &[]).unwrap(),
            json!({"elements": [{"type": "install"}], "finished": [{"status": "done"}], "state": "running"})
        );
        assert_eq!(is_running_in(slot, &[]).unwrap(), json!(true));
    }
}
