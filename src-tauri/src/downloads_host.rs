//! The shell's [`Host`] and [`Emitter`] for the Rust download manager (Phase 93, STO-04).
//!
//! The host is what the queue asks of the app around a run: connectivity, the Epic status page, the known-fixes fetch, size
//! texts, the GOG redistributables element, the delete behind "cancel and remove files", titles, notifications, dialogs and
//! the log. The emitter is the two pushes to the renderer. Both are over the contexts the shell already owns; nothing here
//! goes through the sidecar, and nothing here starts a process of its own.
//!
//! **The cancel-delete** removes a folder named by a persisted queue element and a library entry, so neither is trusted:
//! [`resolve_cancel_folder`] holds the folder strictly inside its root, and the removal itself is `gamelib-safety`'s guarded
//! one, under the known-installs census and the home folders. For a legendary install whose folder was removed, it also
//! deletes legendary's `tmp/<app>.resume`.
//!
//! **Steam** is answered by its own crates, in process: the size by the store appdetails read, the head check by
//! `steaminstall_queue_head_installed` and the cancel-delete by `steaminstall_delete_cancelled`. A Steam install folder can
//! be shared by several games, so nothing here resolves or removes one itself.
//!
//! [`crate::downloads_dispatch::install`] puts [`ShellHost`] and [`ShellEmitter`] in the `DownloadsCtx`, after the store
//! contexts are installed.

use std::path::{Component, Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use gamelib_core::emitter::FrontendEmitter;
use gamelib_core::shutdown::Shutdown;
use gamelib_downloads::element;
use gamelib_downloads::handle::QueueState;
use gamelib_downloads::ports::{BoxFuture, CancelDelete, Dialog, Emitter, Host};
use gamelib_gog::redist::{
    covers, read_redist_manifest, RedistManifest, RedistManifestRead, REDIST_MANIFEST_NAME,
};
use gamelib_launch::ctx::LaunchCtx;
use gamelib_launch::prepare::epic::{epic_service_offline, EpicService};
use gamelib_log::{Level, Prefix};
use gamelib_safety::census::known_install_key;
use gamelib_safety::remove::remove_tree;
use gamelib_safety::safe_path::CaseMode;
use gamelib_safety::wire::{Known, Outcome, Request, Target, TargetKind};
use gamelib_steamlib::owner::Owner;
use gamelib_store::json::Json;
use serde_json::{json, Value};

use crate::in_app_dialog;
use crate::native_router::on_plain_thread;
use crate::safety_native::protected_roots_now;
use crate::{
    gog_dispatch, knownfix_dispatch, launch_dispatch, legendary_dispatch, nile_dispatch,
    safety_dispatch, sideload_dispatch, steaminstall_dispatch,
};

/// The size text of a download whose size is not known.
const UNKNOWN_SIZE: &str = "?? MB";

/// The registrant a known-fixes fetch holds.
const KNOWN_FIXES_REGISTRANT: &str = "downloads-known-fixes";

/// The registrant a cancel-delete holds.
const CANCEL_DELETE_REGISTRANT: &str = "downloads-cancel-delete";

/// The registrant the Steam head check holds: a yes clears the install's resume breadcrumb.
const STEAM_HEAD_REGISTRANT: &str = "downloads-steam-head";

/// How many times a delete that failed is tried again, and how long it waits before each: a runner that was just aborted
/// can still be letting go of its files (the TS `rm` options `maxRetries: 5, retryDelay: 200`).
const DELETE_RETRIES: u32 = 5;
const DELETE_RETRY_DELAY: Duration = Duration::from_millis(200);

/// What an element's install info is asked for with.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct InfoQuery {
    pub(crate) runner: String,
    pub(crate) app: String,
    pub(crate) platform: Option<String>,
    pub(crate) branch: Option<String>,
    pub(crate) build: Option<String>,
}

impl InfoQuery {
    fn of(element: &Json) -> Option<InfoQuery> {
        Some(InfoQuery {
            runner: element::runner(element)?.to_owned(),
            app: element::app_name(element)?.to_owned(),
            platform: element::platform(element).map(str::to_owned),
            branch: element::branch(element).map(str::to_owned),
            build: element::build(element).map(str::to_owned),
        })
    }
}

/// The update element of the GOG redistributables, and what is installed of them.
pub(crate) struct GogRedist {
    pub(crate) element: Value,
    /// The redist folder's manifest, `None` when there is none that can be read.
    pub(crate) installed: Option<RedistManifest>,
}

/// What the host asks of the store crates. Production is [`InstalledStores`]; a test scripts it.
pub(crate) trait HostStores: Send + Sync + 'static {
    /// The game's library entry, or `None` when the runner's library has none.
    fn game_info(&self, runner: &str, app: &str) -> Option<Value>;

    /// The runner's install info for `query` (`null` when the runner has none).
    fn install_info(&self, query: InfoQuery) -> BoxFuture<Result<Value, String>>;

    /// `None` while there is no GOG context to build the element over.
    fn gog_redist(&self) -> Option<GogRedist>;

    /// Downloads the game's known fixes. A failure is logged and not returned.
    fn fetch_known_fixes(&self, app: String, runner: String) -> BoxFuture<Result<(), String>>;

    /// Every other game's install, for the removal guard. `None` when they could not all be listed.
    fn known_installs(&self, runner: &str, app: &str) -> Option<Vec<Known>>;

    /// The title of the game each key of `known` names, as a key-to-title object, for a refusal notice.
    fn known_titles(&self, known: &[Known]) -> Value;

    /// The `steamcm_store_appdetails` reply for `app`.
    fn steam_appdetails(&self, app: String) -> BoxFuture<Result<Value, String>>;

    /// Runs one `steaminstall_*` op to its answer. Blocks, so it is called from a plain thread.
    fn steam_install_op(&self, op: &'static str, args: Value) -> Result<Value, String>;

    /// Legendary's on-disk layout, `None` before the legendary context exists.
    fn legendary_paths(&self) -> Option<gamelib_legendary::ctx::LegendaryPaths>;
}

/// The Steam library's entry for `app`; none without a library owner.
fn steam_library_info(owner: Option<&Owner>, app: &str) -> Option<Value> {
    Some(owner?.get(app)?.to_value())
}

/// [`HostStores`] over the process's installed contexts.
struct InstalledStores;

impl HostStores for InstalledStores {
    fn game_info(&self, runner: &str, app: &str) -> Option<Value> {
        match runner {
            "gog" => {
                let ctx = gog_dispatch::gog_ctx()?;
                Some(gamelib_gog::library::overlay::game_info(ctx, app)?.to_value())
            }
            "legendary" => {
                let ctx = legendary_dispatch::legendary_ctx()?;
                let info = gamelib_legendary::library::game_info(ctx, app, false).ok()??;
                Some(info.to_value())
            }
            "nile" => {
                let ctx = nile_dispatch::nile_ctx()?;
                Some(gamelib_nile::library::load::get_game_info(ctx, app, false)?.to_value())
            }
            "sideload" => {
                let ctx = sideload_dispatch::sideload_ctx()?;
                Some(gamelib_sideload::library::game_info(ctx, app))
            }
            "steam" => {
                steam_library_info(gamelib_steamlib::dispatch::facade::current().as_ref(), app)
            }
            _ => None,
        }
    }

    fn install_info(&self, query: InfoQuery) -> BoxFuture<Result<Value, String>> {
        Box::pin(async move {
            let host = launch_dispatch::runner_host();
            match query.runner.as_str() {
                "gog" => {
                    let op = "gog_install_info";
                    let ctx = gog_dispatch::gog_ctx()
                        .cloned()
                        .ok_or_else(|| [op, ":not-ready"].concat())?;
                    let mut options = serde_json::Map::new();
                    for (key, value) in [("branch", query.branch), ("build", query.build)] {
                        if let Some(value) = value {
                            options.insert(key.to_owned(), Value::String(value));
                        }
                    }
                    let args = [
                        json!(query.app),
                        json!(query.platform),
                        options.into(),
                        host,
                    ];
                    on_plain_thread(op, move || gamelib_gog::dispatch_sync(op, &args, &ctx)).await?
                }
                "legendary" => {
                    let op = "legendary_get_install_info";
                    let ctx = legendary_dispatch::legendary_ctx()
                        .cloned()
                        .ok_or_else(|| [op, ":not-ready"].concat())?;
                    let args = [
                        json!({ "appName": query.app, "installPlatform": query.platform }),
                        host,
                    ];
                    on_plain_thread(op, move || {
                        gamelib_legendary::dispatch_sync(op, &args, &ctx)
                    })
                    .await?
                }
                "nile" => {
                    let op = "nile_install_info";
                    let ctx = nile_dispatch::nile_ctx()
                        .cloned()
                        .ok_or_else(|| [op, ":not-ready"].concat())?;
                    let args = [json!(query.app), host];
                    on_plain_thread(op, move || gamelib_nile::dispatch_sync(op, &args, &ctx))
                        .await?
                }
                _ => Ok(Value::Null),
            }
        })
    }

    fn gog_redist(&self) -> Option<GogRedist> {
        let ctx = gog_dispatch::gog_ctx()?;
        let game_info = gamelib_gog::library::overlay::game_info(ctx, "gog-redist")
            .map_or_else(|| json!({}), |info| info.to_value());
        let manifest = ctx.paths.gog_redist_path.join(REDIST_MANIFEST_NAME);
        Some(GogRedist {
            element: gamelib_gog::redist::queue_element(ctx, &game_info),
            installed: match read_redist_manifest(&manifest) {
                RedistManifestRead::Parsed(manifest) => Some(manifest),
                _ => None,
            },
        })
    }

    fn fetch_known_fixes(&self, app: String, runner: String) -> BoxFuture<Result<(), String>> {
        Box::pin(async move {
            let ctx = knownfix_dispatch::knownfix_ctx()
                .cloned()
                .ok_or_else(|| "not-ready".to_owned())?;
            let runner = gamelib_knownfix::types::Runner::parse(&runner)
                .ok_or_else(|| "unknown runner".to_owned())?;
            // Never fails: it writes its own `Known fixes fetch failed for <app>: <error>` warning.
            gamelib_knownfix::remote::fetch_remote_known_fixes(&ctx, &app, runner).await;
            Ok(())
        })
    }

    fn known_installs(&self, runner: &str, app: &str) -> Option<Vec<Known>> {
        safety_dispatch::census_for(runner, app)
    }

    fn known_titles(&self, known: &[Known]) -> Value {
        safety_dispatch::titles_for(known)
    }

    fn steam_appdetails(&self, app: String) -> BoxFuture<Result<Value, String>> {
        Box::pin(async move {
            let op = "steamcm_store_appdetails";
            on_plain_thread(op, move || {
                gamelib_steamcm::dispatch(op, &[json!({ "appId": app })])
            })
            .await?
        })
    }

    fn steam_install_op(&self, op: &'static str, args: Value) -> Result<Value, String> {
        let ctx = steaminstall_dispatch::op_ctx();
        let settings = steaminstall_dispatch::op_settings().unwrap_or_default();
        gamelib_steaminstall::ops::dispatch(op, ctx.as_ref(), &settings, &[args])
    }

    fn legendary_paths(&self) -> Option<gamelib_legendary::ctx::LegendaryPaths> {
        legendary_dispatch::legendary_ctx().map(|ctx| ctx.paths.clone())
    }
}

/// The folder a cancelled download's files are removed from: `folder` lies strictly inside `root`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct CancelFolder {
    pub(crate) root: String,
    pub(crate) folder: PathBuf,
}

/// Where the files of a cancelled download are (the TS `removeFolder` up to its delete): `folder_name` under `path`, or under
/// `default_install_path` when `path` is `default`. `Err` is the warning to log, and nothing may then be deleted: a root that
/// is not a plain absolute path, or a folder name that is empty, is the root itself, is absolute or has a `..` in it.
pub(crate) fn resolve_cancel_folder(
    path: &str,
    folder_name: &str,
    default_install_path: &str,
) -> Result<CancelFolder, String> {
    let refused_name = || format!("removeFolder: refusing folder name \"{folder_name}\"");
    let rejected_root = |why: &str| format!("removeFolder: rejected path ({why})");
    let (root, name) = if path == "default" {
        (
            default_install_path.replace('\'', ""),
            folder_name.to_owned(),
        )
    } else {
        if path.contains('\0') {
            return Err(rejected_root("contains a NUL byte"));
        }
        if path.trim().is_empty() {
            return Err(rejected_root("empty"));
        }
        (path.replace('\'', ""), folder_name.replace('\'', ""))
    };
    if root.is_empty() {
        return Err(refused_name());
    }
    if root.contains('\0') {
        return Err(rejected_root("contains a NUL byte"));
    }
    if !Path::new(&root).is_absolute() {
        return Err(rejected_root("not absolute"));
    }
    if root.split(['/', '\\']).any(|segment| segment == "..") {
        return Err(rejected_root("contains a \"..\" segment"));
    }
    if name.contains('\0') {
        return Err(refused_name());
    }
    let mut folder = PathBuf::from(&root);
    let mut depth = 0;
    for component in Path::new(&name).components() {
        match component {
            Component::Normal(part) => {
                folder.push(part);
                depth += 1;
            }
            Component::CurDir => {}
            Component::ParentDir | Component::RootDir | Component::Prefix(_) => {
                return Err(refused_name());
            }
        }
    }
    if depth == 0 {
        return Err(refused_name());
    }
    Ok(CancelFolder { root, folder })
}

/// The size text of an install info: its manifest's download size as `filesize(bytes, { base: 2 })`, or `?? MB` when there is
/// none or it is zero.
fn size_of(info: &Value) -> String {
    match info["manifest"]["download_size"].as_f64() {
        Some(bytes) if bytes != 0.0 && bytes.is_finite() => {
            gamelib_info::sysinfo::format::filesize(bytes, true)
        }
        _ => UNKNOWN_SIZE.to_owned(),
    }
}

/// A Steam download's size text: an installed copy's recorded size, else the store page's storage figure, else `?? MB`.
/// Never an error: a size that could not be read is not a reason to hold up the queue.
async fn steam_size_text(
    stores: &dyn HostStores,
    log: &LogFn,
    element: &Json,
    app: String,
) -> String {
    let params = element
        .get("params")
        .map(Json::to_value)
        .unwrap_or(Value::Null);
    let info = &params["gameInfo"];
    if info["is_installed"] == json!(true) {
        if let Some(size) = info["install"]["install_size"]
            .as_str()
            .filter(|size| !size.is_empty())
        {
            return size.to_owned();
        }
    }
    // The id becomes part of a URL.
    if app.is_empty() || !app.bytes().all(|b| b.is_ascii_digit()) {
        log(
            Level::Warning,
            "getSteamInstallSize: rejected an appId that is not a numeric string",
        );
        return UNKNOWN_SIZE.to_owned();
    }
    let failure = match stores.steam_appdetails(app.clone()).await {
        Ok(reply) if reply["ok"] == json!(true) => {
            return match reply["result"]["storageBytes"].as_f64() {
                Some(bytes) if bytes > 0.0 && bytes.is_finite() => {
                    gamelib_info::sysinfo::format::filesize(bytes, true)
                }
                _ => UNKNOWN_SIZE.to_owned(),
            };
        }
        Ok(reply) => reply["kind"].as_str().unwrap_or("bad-reply").to_owned(),
        Err(error) => error,
    };
    log(
        Level::Warning,
        &format!("getSteamInstallSize: store appdetails failed for appId {app}: {failure}"),
    );
    UNKNOWN_SIZE.to_owned()
}

/// What a `steaminstall_delete_cancelled` answer came to. Anything that is not a delete is a refusal.
fn steam_cancel_delete_of(reply: &Value) -> CancelDelete {
    match reply["status"].as_str() {
        Some("deleted") if reply["keptSharedDirectory"] == json!(true) => {
            CancelDelete::KeptSharedDirectory
        }
        Some("deleted") => CancelDelete::Done,
        Some("refused")
            if matches!(
                reply["reason"].as_str(),
                Some(
                    "no resumable partial install recorded"
                        | "title was installed when the job started"
                        | "install restarted"
                )
            ) =>
        {
            CancelDelete::NothingToDelete
        }
        _ => CancelDelete::Refused,
    }
}

type LogFn = Arc<dyn Fn(Level, &str) + Send + Sync>;

/// The app services behind the download manager's [`Host`] port.
#[derive(Clone)]
pub(crate) struct ShellHost {
    launch: Arc<LaunchCtx>,
    stores: Arc<dyn HostStores>,
    shutdown: Shutdown,
    log: LogFn,
    /// Steam Deck game mode, where no notification is shown.
    game_mode: bool,
}

impl ShellHost {
    /// The host over the process's installed contexts, or `None` before the launch context exists.
    pub(crate) fn installed() -> Option<ShellHost> {
        let launch = Arc::clone(launch_dispatch::launch_ctx()?);
        let sink = Arc::clone(&launch);
        Some(ShellHost {
            log: Arc::new(move |level, message| {
                sink.log_sink
                    .general(Prefix::DownloadManager, level, message);
            }),
            game_mode: std::env::var("XDG_CURRENT_DESKTOP").is_ok_and(|v| v == "gamescope"),
            stores: Arc::new(InstalledStores),
            shutdown: gamelib_core::shutdown::global().clone(),
            launch,
        })
    }

    fn line(&self, level: Level, message: &str) {
        (self.log)(level, message);
    }

    /// The setting a `default` queue path stands for; empty when it is not set.
    fn default_install_path(&self) -> String {
        gamelib_engine::config::global_settings(&self.launch.engine)
            .get("defaultInstallPath")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_owned()
    }

    /// The cancel-delete of a Steam download: the install crate's own, with the census and the protected roots only
    /// the shell holds. It waits for the cancelled run to settle first, so this blocks.
    fn delete_cancelled_steam(&self, app: &str) -> CancelDelete {
        // An unreadable census is sent as `null`, which the guard refuses.
        let known = self.stores.known_installs("steam", app).map(|known| {
            let titles = self.stores.known_titles(&known);
            known
                .into_iter()
                .map(|install| {
                    json!({
                        "title": titles.get(&install.key).cloned().unwrap_or(Value::Null),
                        "key": install.key,
                        "path": install.path,
                    })
                })
                .collect::<Vec<_>>()
        });
        let request = json!({
            "appId": app,
            "knownInstalls": known,
            "protectedRoots": protected_roots_now(&self.launch.engine),
        });
        match self
            .stores
            .steam_install_op("steaminstall_delete_cancelled", request)
        {
            Ok(reply) => steam_cancel_delete_of(&reply),
            Err(error) => {
                self.line(
                    Level::Warning,
                    &format!("SteamCancelDelete: no reply for appId {app}: {error}"),
                );
                CancelDelete::Refused
            }
        }
    }

    /// The body of [`Host::cancel_delete`]. Blocks on the filesystem.
    fn delete_cancelled(&self, element: &Json) -> CancelDelete {
        let (Some(runner), Some(app)) = (element::runner(element), element::app_name(element))
        else {
            self.line(
                Level::Error,
                "Could not remove cancelled download folder: the element names no app or no runner",
            );
            return CancelDelete::Refused;
        };
        // Only an install downloads into a folder of its own. An update's `path` is the installed game, so anything resolved
        // under it is that game's files; an element that does not say which it is is not deleted for either.
        if element::kind(element) != Some(element::Kind::Install) {
            self.line(
                Level::Info,
                "Cancelled download is not an install: the installed game's files are kept",
            );
            return CancelDelete::Done;
        }
        if runner == "steam" {
            return self.delete_cancelled_steam(app);
        }
        let info = self.stores.game_info(runner, app).unwrap_or(Value::Null);
        let Some(folder_name) = info["folder_name"].as_str().filter(|name| !name.is_empty()) else {
            return CancelDelete::Done;
        };
        let path = element::install_path(element).unwrap_or_default();
        let target = match resolve_cancel_folder(path, folder_name, &self.default_install_path()) {
            Ok(target) => target,
            Err(warning) => {
                self.line(Level::Warning, &warning);
                return CancelDelete::Refused;
            }
        };
        let Some(folder) = target.folder.to_str() else {
            self.line(
                Level::Error,
                "Could not remove cancelled download folder: its path is not text",
            );
            return CancelDelete::Refused;
        };
        let request = Request {
            targets: vec![Target {
                id: "cancelled-download".to_owned(),
                path: folder.to_owned(),
                kind: TargetKind::GameInstall,
                trust_root: Some(target.root.clone()),
                executable: None,
            }],
            known_installs: self.stores.known_installs(runner, app),
            self_key: Some(known_install_key(runner, app)),
            protected_roots: protected_roots_now(&self.launch.engine),
        };
        let token = self.shutdown.token();
        let mut retries = 0;
        loop {
            let reply = remove_tree(&request, CaseMode::Auto);
            let reasons = || {
                let reasons: Vec<String> = reply
                    .items
                    .iter()
                    .map(|item| format!("{:?}", item.reason))
                    .collect();
                reasons.join(", ")
            };
            match reply.outcome {
                Outcome::Removed => {
                    if runner == "legendary" {
                        self.remove_legendary_resume(app);
                    }
                    return CancelDelete::Done;
                }
                Outcome::Refused => {
                    self.line(
                        Level::Warning,
                        &format!("removeFolder: refused to delete the folder ({})", reasons()),
                    );
                    return CancelDelete::Refused;
                }
                Outcome::Failed if retries < DELETE_RETRIES && !token.is_cancelled() => {
                    retries += 1;
                    std::thread::sleep(DELETE_RETRY_DELAY);
                }
                Outcome::Failed => {
                    self.line(
                        Level::Error,
                        &format!("Could not remove cancelled download folder: {}", reasons()),
                    );
                    return CancelDelete::Refused;
                }
            }
        }
    }

    /// Removes the resume file of a legendary install whose folder was just deleted: its files are gone.
    fn remove_legendary_resume(&self, app: &str) {
        let Some(paths) = self.stores.legendary_paths() else {
            self.line(
                Level::Warning,
                &format!(
                    "Not removing legendary's resume file for {app}: the legendary context is not ready"
                ),
            );
            return;
        };
        match gamelib_legendary::disk::resume::remove_resume_file(&paths, app) {
            Ok(true) => self.line(
                Level::Info,
                &format!("Removed legendary's resume file for {app}"),
            ),
            Ok(false) => {}
            Err(category) => self.line(
                Level::Warning,
                &format!("Could not remove legendary's resume file for {app} ({category})"),
            ),
        }
    }
}

impl Host for ShellHost {
    fn online(&self) -> bool {
        self.launch.engine.is_online()
    }

    fn epic_outage(&self) -> BoxFuture<bool> {
        let launch = Arc::clone(&self.launch);
        Box::pin(async move { epic_service_offline(&launch, EpicService::EpicGamesStore).await })
    }

    fn fetch_known_fixes(&self, app_name: &str, runner: &str) {
        let fetch = self
            .stores
            .fetch_known_fixes(app_name.to_owned(), runner.to_owned());
        let registrant = self.shutdown.register(KNOWN_FIXES_REGISTRANT);
        let token = self.shutdown.token();
        let log = Arc::clone(&self.log);
        let app = app_name.to_owned();
        tauri::async_runtime::spawn(async move {
            let ended = tokio::select! {
                biased;
                _ = token.cancelled() => Ok(()),
                ended = fetch => ended,
            };
            if let Err(error) = ended {
                log(
                    Level::Warning,
                    &format!("Known fixes fetch failed for {app}: {error}"),
                );
            }
            drop(registrant);
        });
    }

    fn remove_gog_manifest(&self, app_name: &str) {
        // The app name becomes a file name below.
        if !gamelib_gog::library::reads::is_plain_app_name(app_name) {
            self.line(
                Level::Warning,
                "Not removing a gogdl manifest: the app name is not a plain file name",
            );
            return;
        }
        let manifest = self
            .launch
            .engine
            .paths
            .app_folder
            .join("gogdlConfig")
            .join("heroic_gogdl")
            .join("manifests")
            .join(app_name);
        match std::fs::remove_file(manifest) {
            Ok(()) => {}
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(error) => self.line(
                Level::Warning,
                &format!(
                    "Could not remove the gogdl manifest for {app_name}: {}",
                    error.kind()
                ),
            ),
        }
    }

    fn size_text(&self, element: Json) -> BoxFuture<Result<String, String>> {
        let stores = Arc::clone(&self.stores);
        let log = Arc::clone(&self.log);
        Box::pin(async move {
            let query = InfoQuery::of(&element)
                .ok_or_else(|| "the queue element names no app or no runner".to_owned())?;
            match query.runner.as_str() {
                "steam" => return Ok(steam_size_text(&*stores, &log, &element, query.app).await),
                "sideload" => return Ok(UNKNOWN_SIZE.to_owned()),
                // A title another launcher downloads has no size of its own.
                "legendary" => {
                    let info = stores
                        .game_info(&query.runner, &query.app)
                        .unwrap_or(Value::Null);
                    if info["isEAManaged"] == json!(true) || info["isUbisoftManaged"] == json!(true)
                    {
                        return Ok(UNKNOWN_SIZE.to_owned());
                    }
                }
                _ => {}
            }
            Ok(size_of(&stores.install_info(query).await?))
        })
    }

    fn gog_redist_element(&self, element: Json) -> BoxFuture<Result<Option<Json>, String>> {
        let stores = Arc::clone(&self.stores);
        Box::pin(async move {
            let Some(query) = InfoQuery::of(&element) else {
                return Ok(None);
            };
            let windows = query
                .platform
                .as_deref()
                .is_some_and(|platform| platform.eq_ignore_ascii_case("windows"));
            if query.runner != "gog" || !windows {
                return Ok(None);
            }
            let info = stores.install_info(query).await?;
            // No install info is a failed lookup, which is not the same as a game that needs none.
            if !info["manifest"].is_object() {
                return Err("gog_redist_queue_element:no-install-info".to_owned());
            }
            let Some(listed) = info["manifest"].get("dependencies") else {
                return Ok(None);
            };
            let dependencies = match listed {
                Value::Array(_) => listed.clone(),
                _ => json!([]),
            };
            let redist = stores
                .gog_redist()
                .ok_or_else(|| "gog_redist_queue_element:not-ready".to_owned())?;
            let needed: Vec<String> = dependencies
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|id| id.as_str().map(str::to_owned))
                .collect();
            if redist
                .installed
                .as_ref()
                .is_some_and(|installed| covers(installed, &needed))
            {
                return Ok(None);
            }
            let mut queued = redist.element;
            queued["params"]["dependencies"] = dependencies;
            Ok(Some(Json::from(queued)))
        })
    }

    fn steam_head_installed(&self, element: Json) -> BoxFuture<bool> {
        let stores = Arc::clone(&self.stores);
        let shutdown = self.shutdown.clone();
        Box::pin(async move {
            let Some(app) = element::app_name(&element).map(str::to_owned) else {
                return false;
            };
            let params = element
                .get("params")
                .map(Json::to_value)
                .unwrap_or(Value::Null);
            let args = json!({ "appId": app, "params": params });
            let registrant = shutdown.register(STEAM_HEAD_REGISTRANT);
            let answer = on_plain_thread(STEAM_HEAD_REGISTRANT, move || {
                let answer = stores.steam_install_op("steaminstall_queue_head_installed", args);
                drop(registrant);
                answer
            })
            .await;
            // Anything but a definite yes is `false`, an error included.
            matches!(answer, Ok(Ok(Value::Bool(true))))
        })
    }

    fn cancel_delete(&self, element: Json) -> BoxFuture<CancelDelete> {
        let host = self.clone();
        Box::pin(async move {
            let registrant = host.shutdown.register(CANCEL_DELETE_REGISTRANT);
            let log = Arc::clone(&host.log);
            let done = on_plain_thread(CANCEL_DELETE_REGISTRANT, move || {
                let outcome = host.delete_cancelled(&element);
                drop(registrant);
                outcome
            })
            .await;
            done.unwrap_or_else(|error| {
                log(
                    Level::Error,
                    &format!("Could not remove cancelled download folder: {error}"),
                );
                CancelDelete::Refused
            })
        })
    }

    fn game_title(&self, runner: &str, app_name: &str) -> Option<String> {
        let info = self.stores.game_info(runner, app_name)?;
        let title = info["title"].as_str()?;
        (!title.is_empty()).then(|| title.to_owned())
    }

    fn notify(&self, title: &str, body: &str) {
        if self.game_mode {
            self.line(
                Level::Info,
                &format!("notify(): skipped \"{title}\" (Steam Deck game mode)"),
            );
            return;
        }
        match &self.launch.engine.ui {
            Some(ui) => ui.notify(title, body),
            None => self.line(
                Level::Warning,
                &format!("notify(): \"{title}\" was not delivered (no notification service)"),
            ),
        }
    }

    fn dialog(&self, dialog: Dialog) {
        // The dialog is drawn in the main window, which may be hidden or behind a game.
        if let Some(ui) = &self.launch.engine.ui {
            ui.raise_main_window();
        }
        // The shared in-app dialog service builds the frame. The raise above is this host's own choice (it always brings the window
        // back, as the TS download manager did), so the service raises nothing.
        let buttons = dialog
            .buttons
            .into_iter()
            .map(|button| in_app_dialog::DialogButton {
                text: button.text,
                action: button.action,
            })
            .collect();
        in_app_dialog::show(
            self.launch.engine.emitter.as_ref(),
            &in_app_dialog::DialogFrame::new(&dialog.title, &dialog.message, "ERROR")
                .with_buttons(buttons),
            in_app_dialog::RaisePolicy::Never,
            &|| {},
        );
    }

    fn log(&self, level: Level, message: &str) {
        self.line(level, message);
    }
}

/// The renderer pushes behind the download manager's [`Emitter`] port.
pub(crate) struct ShellEmitter {
    emitter: Arc<dyn FrontendEmitter>,
}

impl ShellEmitter {
    pub(crate) fn over(emitter: Arc<dyn FrontendEmitter>) -> ShellEmitter {
        ShellEmitter { emitter }
    }

    /// The emitter over the process's installed launch context, or `None` before there is one.
    pub(crate) fn installed() -> Option<ShellEmitter> {
        let launch = launch_dispatch::launch_ctx()?;
        Some(ShellEmitter::over(Arc::clone(&launch.engine.emitter)))
    }
}

impl Emitter for ShellEmitter {
    fn queue_changed(&self, elements: &[Json], _finished: &[Json], state: QueueState) {
        // The renderer takes the queue and the state; it reads the history when it wants it.
        let elements = Value::Array(elements.iter().map(Json::to_value).collect());
        self.emitter.emit(
            "changedDMQueueInformation",
            vec![elements, json!(state.as_str())],
        );
    }

    fn game_status(&self, payload: Json) {
        self.emitter
            .emit("gameStatusUpdate", vec![payload.to_value()]);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_refusal_with_nothing_to_delete_is_not_a_failed_delete() {
        for reason in [
            "no resumable partial install recorded",
            "title was installed when the job started",
            "install restarted",
        ] {
            let reply = json!({ "status": "refused", "reason": reason });
            assert_eq!(
                steam_cancel_delete_of(&reply),
                CancelDelete::NothingToDelete,
                "{reason}"
            );
        }
        for reply in [
            json!({ "status": "refused", "reason": "contains another install" }),
            json!({ "status": "refused", "reason": "unexpected error: Error: x" }),
            json!({ "status": "refused" }),
            Value::Null,
        ] {
            assert_eq!(
                steam_cancel_delete_of(&reply),
                CancelDelete::Refused,
                "{reply}"
            );
        }
    }
    use crate::legendary_dispatch::tests::{launch_over_app_folder, launch_over_with_emitter};
    use gamelib_downloads::ports::DialogButton;
    use gamelib_engine::sinks::EngineUi;
    use gamelib_testutil::FakeHome;
    use std::sync::Mutex;

    /// What the UI, the emitter and the log saw, in order.
    #[derive(Default)]
    struct Seen(Mutex<Vec<String>>);

    impl Seen {
        fn push(&self, line: String) {
            self.0.lock().unwrap().push(line);
        }

        fn lines(&self) -> Vec<String> {
            self.0.lock().unwrap().clone()
        }
    }

    struct Ui(Arc<Seen>);

    impl EngineUi for Ui {
        fn notify(&self, title: &str, body: &str) {
            self.0.push(format!("notify {title}|{body}"));
        }
        fn show_dialog(&self, _title: &str, _body: &str, _kind: &str, _ack_id: &str) -> bool {
            false
        }
        fn raise_main_window(&self) {
            self.0.push("raise".to_owned());
        }
        fn send_shell_frame(&self, channel: &str, _args: Vec<Value>) {
            self.0.push(format!("sidecar {channel}"));
        }
    }

    struct Pushes(Arc<Seen>);

    impl FrontendEmitter for Pushes {
        fn emit(&self, channel: &str, args: Vec<Value>) {
            self.0.push(format!("{channel} {}", Value::Array(args)));
        }
    }

    #[derive(Default)]
    struct FakeStores {
        game_info: Option<Value>,
        install_info: Value,
        /// The text of the redist folder's manifest; unset is no manifest.
        redist_manifest: Option<String>,
        known: Option<Vec<Known>>,
        fetch_error: Option<String>,
        asked: Mutex<Vec<InfoQuery>>,
        /// What the appdetails read answers; unset is an error.
        appdetails: Option<Value>,
        /// What a `steaminstall_*` op answers; unset is an error.
        steam_answer: Option<Value>,
        steam_ops: Mutex<Vec<(&'static str, Value)>>,
        legendary_paths: Option<gamelib_legendary::ctx::LegendaryPaths>,
    }

    impl HostStores for FakeStores {
        fn game_info(&self, _runner: &str, _app: &str) -> Option<Value> {
            self.game_info.clone()
        }
        fn install_info(&self, query: InfoQuery) -> BoxFuture<Result<Value, String>> {
            self.asked.lock().unwrap().push(query);
            Box::pin(std::future::ready(Ok(self.install_info.clone())))
        }
        fn gog_redist(&self) -> Option<GogRedist> {
            Some(GogRedist {
                element: json!({ "type": "update", "params": { "appName": "gog-redist", "runner": "gog" } }),
                installed: self.redist_manifest.as_deref().and_then(parsed_manifest),
            })
        }
        fn fetch_known_fixes(
            &self,
            _app: String,
            _runner: String,
        ) -> BoxFuture<Result<(), String>> {
            let ended = self.fetch_error.clone().map_or(Ok(()), Err);
            Box::pin(std::future::ready(ended))
        }
        fn known_installs(&self, _runner: &str, _app: &str) -> Option<Vec<Known>> {
            self.known.clone()
        }
        fn known_titles(&self, _known: &[Known]) -> Value {
            json!({ "gog:other": "Other Game" })
        }
        fn steam_appdetails(&self, _app: String) -> BoxFuture<Result<Value, String>> {
            let answer = self
                .appdetails
                .clone()
                .ok_or_else(|| "steamcm_store_appdetails:panic".to_owned());
            Box::pin(std::future::ready(answer))
        }
        fn steam_install_op(&self, op: &'static str, args: Value) -> Result<Value, String> {
            self.steam_ops.lock().unwrap().push((op, args));
            self.steam_answer
                .clone()
                .ok_or_else(|| "steaminstall:not-ready".to_owned())
        }
        fn legendary_paths(&self) -> Option<gamelib_legendary::ctx::LegendaryPaths> {
            self.legendary_paths.clone()
        }
    }

    struct Rig {
        home: FakeHome,
        seen: Arc<Seen>,
        host: ShellHost,
        stores: Arc<FakeStores>,
    }

    fn rig(stores: FakeStores) -> Rig {
        let home = FakeHome::new("downloads-host-");
        let seen: Arc<Seen> = Arc::default();
        let launch = launch_over_with_emitter(
            home.root(),
            Some(Arc::new(Ui(Arc::clone(&seen)))),
            Some(Arc::new(Pushes(Arc::clone(&seen)))),
        );
        let stores = Arc::new(stores);
        let logged = Arc::clone(&seen);
        let host = ShellHost {
            launch,
            stores: Arc::clone(&stores) as Arc<dyn HostStores>,
            shutdown: Shutdown::new(),
            log: Arc::new(move |level, message| logged.push(format!("{level:?} {message}"))),
            game_mode: false,
        };
        Rig {
            home,
            seen,
            host,
            stores,
        }
    }

    fn block<T>(future: impl std::future::Future<Output = T>) -> T {
        tauri::async_runtime::block_on(future)
    }

    fn element(runner: &str, path: &str, platform: &str) -> Json {
        Json::from(json!({
            "type": "install",
            "params": { "appName": "app", "runner": runner, "path": path, "platformToInstall": platform }
        }))
    }

    fn abs() -> &'static str {
        if cfg!(windows) {
            r"C:\abs"
        } else {
            "/abs"
        }
    }

    #[test]
    fn a_default_path_resolves_under_the_default_install_path() {
        let resolved = resolve_cancel_folder("default", "Game", abs()).unwrap();
        assert_eq!(resolved.root, abs());
        assert_eq!(resolved.folder, Path::new(abs()).join("Game"));
    }

    #[test]
    fn apostrophes_leave_the_root_and_a_given_paths_folder_name() {
        let quoted = format!("'{}'", abs());
        let resolved = resolve_cancel_folder("default", "It's", &quoted).unwrap();
        assert_eq!(resolved.folder, Path::new(abs()).join("It's"));
        let resolved = resolve_cancel_folder(abs(), "It's", "").unwrap();
        assert_eq!(resolved.folder, Path::new(abs()).join("Its"));
    }

    #[test]
    fn a_folder_name_that_is_the_root_or_leaves_it_is_refused_with_the_ts_warning() {
        for name in [
            "",
            ".",
            "./",
            "../x",
            "..",
            "a/../../x",
            "/etc",
            "'",
            "a\0b",
        ] {
            assert_eq!(
                resolve_cancel_folder(abs(), name, abs()),
                Err(format!("removeFolder: refusing folder name \"{name}\"")),
                "{name:?}"
            );
        }
        for name in ["", ".", "../x", "/etc"] {
            assert!(
                resolve_cancel_folder("default", name, abs()).is_err(),
                "default {name:?}"
            );
        }
    }

    #[test]
    fn a_root_that_is_not_a_plain_absolute_path_is_refused_with_the_ts_warning() {
        let dotted = Path::new(abs()).join("..").to_string_lossy().into_owned();
        for (path, why) in [
            ("relative", "not absolute"),
            ("", "empty"),
            ("   ", "empty"),
            ("a\0b", "contains a NUL byte"),
            (dotted.as_str(), "contains a \"..\" segment"),
        ] {
            assert_eq!(
                resolve_cancel_folder(path, "x", abs()),
                Err(format!("removeFolder: rejected path ({why})")),
                "{path:?}"
            );
        }
        assert_eq!(
            resolve_cancel_folder("default", "x", ""),
            Err("removeFolder: refusing folder name \"x\"".to_owned())
        );
    }

    /// A host whose library says the game's folder is `folder_name`, with `known` as the other installs, and a games folder
    /// holding `Game/data.bin` and `Other/keep.bin`.
    fn delete_rig(folder_name: &str, known: Option<Vec<Known>>) -> (Rig, PathBuf) {
        let rig = rig(FakeStores {
            game_info: Some(json!({ "folder_name": folder_name })),
            known,
            ..FakeStores::default()
        });
        let games = rig.home.root().join("games");
        for (folder, file) in [("Game", "data.bin"), ("Other", "keep.bin")] {
            std::fs::create_dir_all(games.join(folder)).unwrap();
            std::fs::write(games.join(folder).join(file), b"x").unwrap();
        }
        (rig, games)
    }

    #[test]
    fn a_cancel_delete_removes_the_games_folder_and_nothing_beside_it() {
        let (rig, games) = delete_rig("Game", Some(Vec::new()));
        let element = element("gog", &games.to_string_lossy(), "Windows");
        assert_eq!(block(rig.host.cancel_delete(element)), CancelDelete::Done);
        assert!(!games.join("Game").exists());
        assert!(games.join("Other").join("keep.bin").exists());
        assert!(rig.host.shutdown.drain(Duration::ZERO).is_empty());
    }

    #[test]
    fn a_cancel_delete_under_the_default_path_reads_the_setting() {
        let (rig, games) = delete_rig("Game", Some(Vec::new()));
        std::fs::write(
            rig.home.root().join("config.json"),
            json!({ "version": "v0", "defaultSettings": { "defaultInstallPath": games.to_string_lossy() } })
                .to_string(),
        )
        .unwrap();
        let element = element("legendary", "default", "Windows");
        assert_eq!(block(rig.host.cancel_delete(element)), CancelDelete::Done);
        assert!(!games.join("Game").exists());
    }

    #[test]
    fn a_cancel_delete_of_an_escaping_folder_name_deletes_nothing() {
        let (rig, games) = delete_rig("../games/Other", Some(Vec::new()));
        let element = element("nile", &games.to_string_lossy(), "Windows");
        assert_eq!(
            block(rig.host.cancel_delete(element)),
            CancelDelete::Refused
        );
        assert!(games.join("Other").join("keep.bin").exists());
        assert_eq!(
            rig.seen.lines(),
            vec!["Warning removeFolder: refusing folder name \"../games/Other\"".to_owned()]
        );
    }

    #[test]
    fn a_cancel_delete_of_a_folder_that_holds_another_games_install_is_refused() {
        let (rig, games) = delete_rig("Game", None);
        let other = Known {
            key: "gog:other".to_owned(),
            path: games
                .join("Game")
                .join("nested")
                .to_string_lossy()
                .into_owned(),
        };
        std::fs::create_dir_all(&other.path).unwrap();
        let guarded = ShellHost {
            stores: Arc::new(FakeStores {
                game_info: Some(json!({ "folder_name": "Game" })),
                known: Some(vec![other]),
                ..FakeStores::default()
            }),
            ..rig.host.clone()
        };
        let element = element("gog", &games.to_string_lossy(), "Windows");
        assert_eq!(block(guarded.cancel_delete(element)), CancelDelete::Refused);
        assert!(games.join("Game").join("data.bin").exists());
    }

    #[test]
    fn a_cancel_delete_of_a_folder_the_app_or_a_setting_names_is_refused() {
        let mut rig = rig(FakeStores::default());
        let root = rig.home.root().to_path_buf();
        let app_folder = root.join("appdata");
        rig.host.launch = launch_over_app_folder(&root, app_folder.clone(), None, None);
        let install = root.join("elsewhere").join("installs");
        let prefix = root.join("elsewhere").join("wineprefix");
        std::fs::create_dir_all(&app_folder).unwrap();
        std::fs::write(
            app_folder.join("config.json"),
            json!({ "version": "v0", "defaultSettings": {
                "defaultInstallPath": install.to_string_lossy(),
                "sharedWinePrefix": prefix.to_string_lossy(),
            } })
            .to_string(),
        )
        .unwrap();
        let game_folder = root.join("home").join("Games").join("GameLib");
        let shared = game_folder.join("Prefixes").join("shared");
        // Deepest first, so a delete that wrongly succeeds cannot take a later case's folder with it.
        for protected in [app_folder, shared, game_folder, install, prefix] {
            std::fs::create_dir_all(&protected).unwrap();
            std::fs::write(protected.join("keep.bin"), b"k").unwrap();
            let name = protected.file_name().unwrap().to_string_lossy();
            let host = ShellHost {
                stores: Arc::new(FakeStores {
                    game_info: Some(json!({ "folder_name": name })),
                    known: Some(Vec::new()),
                    ..FakeStores::default()
                }),
                ..rig.host.clone()
            };
            let parent = protected.parent().unwrap().to_string_lossy().into_owned();
            assert_eq!(
                block(host.cancel_delete(element("gog", &parent, "Windows"))),
                CancelDelete::Refused,
                "{protected:?}"
            );
            assert!(protected.join("keep.bin").exists(), "{protected:?}");
        }
        assert_eq!(
            rig.seen.lines(),
            vec!["Warning removeFolder: refused to delete the folder (IsProtectedRoot)"; 5]
        );
    }

    #[test]
    fn a_cancel_delete_with_no_census_is_refused() {
        let (rig, games) = delete_rig("Game", None);
        let element = element("gog", &games.to_string_lossy(), "Windows");
        assert_eq!(
            block(rig.host.cancel_delete(element)),
            CancelDelete::Refused
        );
        assert!(games.join("Game").join("data.bin").exists());
    }

    #[test]
    fn a_cancel_delete_with_no_folder_name_has_nothing_to_delete() {
        let (rig, games) = delete_rig("", Some(Vec::new()));
        let element = element("sideload", &games.to_string_lossy(), "Windows");
        assert_eq!(block(rig.host.cancel_delete(element)), CancelDelete::Done);
        assert!(games.join("Game").join("data.bin").exists());
    }

    /// An update's `path` is the game folder itself, so `path` + `folder_name` is a folder inside the installed game (93 review
    /// CR-03). Anything that does not say it is an install is treated the same way.
    #[test]
    fn a_cancel_delete_of_anything_but_an_install_deletes_nothing() {
        for kind in [json!("update"), json!("repair"), Value::Null] {
            for runner in ["gog", "legendary", "nile"] {
                let rig = rig(FakeStores {
                    game_info: Some(json!({ "folder_name": "Foo" })),
                    known: Some(Vec::new()),
                    ..FakeStores::default()
                });
                let game = rig.home.root().join("Foo");
                std::fs::create_dir_all(game.join("Foo")).unwrap();
                std::fs::write(game.join("Foo").join("keep"), b"save").unwrap();
                let mut update = element(runner, &game.to_string_lossy(), "Windows").to_value();
                if kind.is_null() {
                    update.as_object_mut().unwrap().remove("type");
                } else {
                    update["type"] = kind.clone();
                }
                assert_eq!(
                    block(rig.host.cancel_delete(Json::from(update))),
                    CancelDelete::Done
                );
                assert!(game.join("Foo").join("keep").exists(), "{runner} {kind}");
            }
        }
    }

    #[test]
    fn a_cancel_delete_of_a_steam_update_is_never_sent() {
        let rig = rig(FakeStores {
            known: Some(Vec::new()),
            steam_answer: Some(json!({ "status": "deleted" })),
            ..FakeStores::default()
        });
        let mut update = steam_element(json!({})).to_value();
        update["type"] = json!("update");
        assert_eq!(
            block(rig.host.cancel_delete(Json::from(update))),
            CancelDelete::Done
        );
        assert!(rig.stores.steam_ops.lock().unwrap().is_empty());
    }

    /// `rig`'s host with a legendary library entry for `folder_name`, a readable or unreadable census and legendary paths
    /// under the home, where `tmp/app.resume` is written. Answers the host and that file's path.
    fn legendary_resume_host(
        rig: &Rig,
        folder_name: &str,
        known: Option<Vec<Known>>,
    ) -> (ShellHost, PathBuf) {
        let paths = gamelib_legendary::ctx::LegendaryPaths::derive(
            rig.home.root(),
            &rig.home.root().join("tools"),
            None,
        );
        let resume = paths.config_dir.join("tmp").join("app.resume");
        std::fs::create_dir_all(paths.config_dir.join("tmp")).unwrap();
        std::fs::write(&resume, b"x").unwrap();
        let host = ShellHost {
            stores: Arc::new(FakeStores {
                game_info: Some(json!({ "folder_name": folder_name })),
                known,
                legendary_paths: Some(paths),
                ..FakeStores::default()
            }),
            ..rig.host.clone()
        };
        (host, resume)
    }

    #[test]
    fn a_legendary_cancel_delete_also_removes_its_resume_file() {
        let (rig, games) = delete_rig("Game", Some(Vec::new()));
        let (host, resume) = legendary_resume_host(&rig, "Game", Some(Vec::new()));
        let other = resume.with_file_name("other.resume");
        std::fs::write(&other, b"x").unwrap();
        let element = element("legendary", &games.to_string_lossy(), "Windows");
        assert_eq!(block(host.cancel_delete(element)), CancelDelete::Done);
        assert!(!games.join("Game").exists());
        assert!(!resume.exists());
        assert!(other.exists());
    }

    #[test]
    fn a_refused_legendary_cancel_delete_keeps_the_resume_file() {
        let (rig, games) = delete_rig("Game", None);
        let (host, resume) = legendary_resume_host(&rig, "Game", None);
        let element = element("legendary", &games.to_string_lossy(), "Windows");
        assert_eq!(block(host.cancel_delete(element)), CancelDelete::Refused);
        assert!(games.join("Game").join("data.bin").exists());
        assert!(resume.exists());
    }

    #[test]
    fn a_cancel_delete_that_deletes_nothing_keeps_legendarys_resume_file() {
        for (case, runner, kind, folder_name) in [
            ("a gog install", "gog", "install", "Game"),
            ("a legendary update", "legendary", "update", "Game"),
            ("no folder name", "legendary", "install", ""),
        ] {
            let (rig, games) = delete_rig(folder_name, Some(Vec::new()));
            let (host, resume) = legendary_resume_host(&rig, folder_name, Some(Vec::new()));
            let mut element = element(runner, &games.to_string_lossy(), "Windows").to_value();
            element["type"] = json!(kind);
            assert_eq!(
                block(host.cancel_delete(Json::from(element))),
                CancelDelete::Done,
                "{case}"
            );
            assert!(resume.exists(), "{case}");
        }
    }

    #[test]
    fn a_resume_file_that_cannot_be_removed_is_logged_without_a_path() {
        let (rig, games) = delete_rig("Game", Some(Vec::new()));
        let (host, resume) = legendary_resume_host(&rig, "Game", Some(Vec::new()));
        // A directory where the file would be: `remove_file` fails on it.
        std::fs::remove_file(&resume).unwrap();
        std::fs::create_dir(&resume).unwrap();
        let element = element("legendary", &games.to_string_lossy(), "Windows");
        assert_eq!(block(host.cancel_delete(element)), CancelDelete::Done);
        let lines = rig.seen.lines();
        let warnings = lines
            .iter()
            .filter(|line| {
                line.starts_with("Warning Could not remove legendary's resume file for app (")
            })
            .count();
        assert_eq!(warnings, 1, "{lines:?}");
        let home = rig.home.root().to_string_lossy().into_owned();
        assert!(!lines.iter().any(|line| line.contains(&home)), "{lines:?}");
    }

    #[test]
    fn size_text_equals_the_goldens_for_known_and_unknown_sizes() {
        let mut checked = 0;
        for golden in [
            include_str!(
                "../crates/gamelib-downloads/tests/fixtures/golden/queue/size_install_info.json"
            ),
            include_str!(
                "../crates/gamelib-downloads/tests/fixtures/golden/queue/size_unknown.json"
            ),
        ] {
            let case: Value = serde_json::from_str(golden).unwrap();
            for (key, game) in case["input"]["games"].as_object().unwrap() {
                let Some(info) = game.get("installInfo") else {
                    continue;
                };
                let expected = match key.as_str() {
                    "nile:kib" => "1.5 KiB",
                    "nile:gib" => "5.5 GiB",
                    _ => UNKNOWN_SIZE,
                };
                assert_eq!(size_of(info), expected, "{key}");
                assert!(
                    golden.contains(&format!("\"size\": \"{expected}\"")),
                    "the golden never shows {expected} for {key}"
                );
                checked += 1;
            }
        }
        assert!(checked >= 3, "checked {checked} recorded sizes");
        assert_eq!(size_of(&Value::Null), UNKNOWN_SIZE);
    }

    #[test]
    fn size_text_asks_the_runner_with_the_elements_platform_branch_and_build() {
        let rig = rig(FakeStores {
            install_info: json!({ "manifest": { "download_size": 1073741824u64 } }),
            ..FakeStores::default()
        });
        let element = Json::from(json!({ "params": {
            "appName": "app", "runner": "gog", "platformToInstall": "osx", "branch": "beta", "build": "42"
        }}));
        assert_eq!(block(rig.host.size_text(element)), Ok("1 GiB".to_owned()));
        assert_eq!(
            *rig.stores.asked.lock().unwrap(),
            vec![InfoQuery {
                runner: "gog".to_owned(),
                app: "app".to_owned(),
                platform: Some("osx".to_owned()),
                branch: Some("beta".to_owned()),
                build: Some("42".to_owned()),
            }]
        );
    }

    #[test]
    fn a_title_another_launcher_downloads_and_a_sideload_have_no_size() {
        for flag in ["isEAManaged", "isUbisoftManaged"] {
            let rig = rig(FakeStores {
                game_info: Some(json!({ flag: true })),
                ..FakeStores::default()
            });
            let size = block(rig.host.size_text(element("legendary", "/g", "Windows")));
            assert_eq!(size, Ok(UNKNOWN_SIZE.to_owned()));
            assert!(rig.stores.asked.lock().unwrap().is_empty());
        }
        let rig = rig(FakeStores::default());
        let size = block(rig.host.size_text(element("sideload", "/g", "Windows")));
        assert_eq!(size, Ok(UNKNOWN_SIZE.to_owned()));
        assert!(rig.stores.asked.lock().unwrap().is_empty());
    }

    fn steam_element(game_info: Value) -> Json {
        Json::from(json!({
            "type": "install",
            "params": { "appName": "620", "runner": "steam", "path": "/g", "gameInfo": game_info }
        }))
    }

    #[test]
    fn a_steam_size_is_the_store_pages_storage_figure() {
        let rig = rig(FakeStores {
            appdetails: Some(json!({ "ok": true, "result": { "storageBytes": 1073741824u64 } })),
            ..FakeStores::default()
        });
        let size = block(rig.host.size_text(steam_element(json!({}))));
        assert_eq!(size, Ok("1 GiB".to_owned()));
    }

    #[test]
    fn an_installed_steam_copy_keeps_its_recorded_size() {
        let rig = rig(FakeStores::default());
        let installed = json!({ "is_installed": true, "install": { "install_size": "3.2 GiB" } });
        assert_eq!(
            block(rig.host.size_text(steam_element(installed))),
            Ok("3.2 GiB".to_owned())
        );
        assert!(rig.seen.lines().is_empty(), "the store was not asked");
    }

    #[test]
    fn an_unknown_steam_size_is_the_unknown_text_and_never_an_error() {
        let replies = [
            None,
            Some(json!({ "ok": false, "kind": "timeout" })),
            Some(json!({ "ok": true, "result": { "storageBytes": null } })),
            Some(json!({ "ok": true, "result": { "storageBytes": 0 } })),
        ];
        for reply in replies {
            let rig = rig(FakeStores {
                appdetails: reply.clone(),
                ..FakeStores::default()
            });
            let size = block(rig.host.size_text(steam_element(json!({}))));
            assert_eq!(size, Ok("?? MB".to_owned()), "{reply:?}");
        }
    }

    #[test]
    fn a_steam_size_is_not_asked_for_an_id_that_is_not_a_number() {
        let rig = rig(FakeStores {
            appdetails: Some(json!({ "ok": true, "result": { "storageBytes": 1024 } })),
            ..FakeStores::default()
        });
        let element = Json::from(json!({ "params": { "appName": "620/../1", "runner": "steam" } }));
        assert_eq!(block(rig.host.size_text(element)), Ok("?? MB".to_owned()));
    }

    #[test]
    fn the_head_is_installed_only_on_the_functions_true() {
        for (answer, installed) in [
            (Some(json!(true)), true),
            (Some(json!(false)), false),
            (Some(json!("true")), false),
            (None, false),
        ] {
            let rig = rig(FakeStores {
                steam_answer: answer.clone(),
                ..FakeStores::default()
            });
            let element = steam_element(json!({}));
            assert_eq!(
                block(rig.host.steam_head_installed(element.clone())),
                installed,
                "{answer:?}"
            );
            assert_eq!(
                *rig.stores.steam_ops.lock().unwrap(),
                vec![(
                    "steaminstall_queue_head_installed",
                    json!({ "appId": "620", "params": element.get("params").unwrap().to_value() })
                )]
            );
            assert!(rig.host.shutdown.drain(Duration::ZERO).is_empty());
        }
    }

    #[test]
    fn a_steam_cancel_delete_answers_what_the_delete_function_answered() {
        for (answer, outcome) in [
            (Some(json!({ "status": "deleted" })), CancelDelete::Done),
            (
                Some(json!({ "status": "deleted", "keptSharedDirectory": true })),
                CancelDelete::KeptSharedDirectory,
            ),
            (
                Some(json!({ "status": "refused", "reason": "install restarted" })),
                CancelDelete::NothingToDelete,
            ),
            (Some(json!({})), CancelDelete::Refused),
            (None, CancelDelete::Refused),
        ] {
            let rig = rig(FakeStores {
                known: Some(Vec::new()),
                steam_answer: answer.clone(),
                ..FakeStores::default()
            });
            assert_eq!(
                block(rig.host.cancel_delete(steam_element(json!({})))),
                outcome,
                "{answer:?}"
            );
        }
    }

    #[test]
    fn a_steam_cancel_delete_is_sent_the_census_with_titles_and_the_protected_roots() {
        let known = |key: &str, path: &str| Known {
            key: key.to_owned(),
            path: path.to_owned(),
        };
        let rig = rig(FakeStores {
            known: Some(vec![known("gog:other", "/o"), known("nile:untitled", "/u")]),
            steam_answer: Some(json!({ "status": "deleted" })),
            ..FakeStores::default()
        });
        let games = rig.home.root().join("elsewhere");
        std::fs::write(
            rig.home.root().join("config.json"),
            json!({ "version": "v0", "defaultSettings": { "defaultInstallPath": games.to_string_lossy() } })
                .to_string(),
        )
        .unwrap();
        block(rig.host.cancel_delete(steam_element(json!({}))));
        let ops = rig.stores.steam_ops.lock().unwrap();
        assert_eq!(ops.len(), 1);
        let (op, request) = &ops[0];
        assert_eq!(*op, "steaminstall_delete_cancelled");
        assert_eq!(request["appId"], "620");
        assert_eq!(
            request["knownInstalls"],
            json!([
                { "key": "gog:other", "path": "/o", "title": "Other Game" },
                { "key": "nile:untitled", "path": "/u", "title": null },
            ])
        );
        let roots: Vec<&str> = request["protectedRoots"]
            .as_array()
            .unwrap()
            .iter()
            .map(|root| root.as_str().unwrap())
            .collect();
        let home = &rig.host.launch.engine.paths.user_home;
        let game_folder = home.join("Games").join("GameLib");
        let prefixes = game_folder.join("Prefixes");
        // The whole list, in order, as the builder this replaced sent it.
        let expected: Vec<String> = [
            home.clone(),
            rig.host.launch.engine.paths.app_folder.clone(),
            game_folder,
            prefixes.clone(),
            prefixes.join("default"),
            prefixes.join("shared"),
            games,
            home.join("Desktop"),
            home.join("Documents"),
            home.join("Downloads"),
            home.join("Applications"),
        ]
        .iter()
        .map(|root| root.to_string_lossy().into_owned())
        .collect();
        assert_eq!(roots, expected);
    }

    #[test]
    fn a_steam_cancel_delete_with_no_census_sends_null() {
        let rig = rig(FakeStores {
            steam_answer: Some(json!({ "status": "refused" })),
            ..FakeStores::default()
        });
        block(rig.host.cancel_delete(steam_element(json!({}))));
        let ops = rig.stores.steam_ops.lock().unwrap();
        assert_eq!(ops[0].1["knownInstalls"], Value::Null);
    }

    /// The redist manifest of `text`, read as production reads it.
    fn parsed_manifest(text: &str) -> Option<RedistManifest> {
        let home = FakeHome::new("downloads-host-redist-");
        let path = home.root().join(REDIST_MANIFEST_NAME);
        std::fs::write(&path, text).unwrap();
        match read_redist_manifest(&path) {
            RedistManifestRead::Parsed(manifest) => Some(manifest),
            _ => None,
        }
    }

    /// A redist manifest with a depot for `ISI` and `MSVC2017`, listing `installed` as installed.
    fn redist_manifest(installed: &[&str]) -> String {
        let depot = |id: &str| json!({ "dependencyId": id, "executable": { "path": format!("__redist/{id}/setup.exe") } });
        json!({ "depots": [depot("ISI"), depot("MSVC2017")], "HGLInstalled": installed })
            .to_string()
    }

    #[test]
    fn a_windows_gog_install_with_a_missing_dependency_gets_the_redist_element() {
        for manifest in [
            Some(redist_manifest(&["ISI"])),
            Some("{ not json".to_owned()),
            None,
        ] {
            let rig = rig(FakeStores {
                install_info: json!({ "manifest": { "dependencies": ["MSVC2017"] } }),
                redist_manifest: manifest.clone(),
                ..FakeStores::default()
            });
            let queued = block(rig.host.gog_redist_element(element("gog", "/g", "Windows")))
                .unwrap()
                .unwrap_or_else(|| panic!("an element with {manifest:?}"))
                .to_value();
            assert_eq!(queued["params"]["appName"], "gog-redist");
            assert_eq!(queued["params"]["dependencies"], json!(["MSVC2017"]));
        }
    }

    #[test]
    fn a_windows_gog_install_whose_dependencies_are_installed_gets_none() {
        let rig = rig(FakeStores {
            install_info: json!({ "manifest": { "dependencies": ["MSVC2017"] } }),
            redist_manifest: Some(redist_manifest(&["ISI", "MSVC2017"])),
            ..FakeStores::default()
        });
        assert_eq!(
            block(rig.host.gog_redist_element(element("gog", "/g", "Windows"))),
            Ok(None)
        );
    }

    #[test]
    fn the_redist_element_is_for_missing_redistributables_on_windows_gog_only() {
        let none_listed = json!({ "manifest": { "dependencies": [] } });
        let complete = Some(redist_manifest(&["ISI"]));
        let cases = [
            ("gog", "Windows", none_listed.clone(), None, true),
            ("gog", "windows", none_listed.clone(), complete, false),
            ("gog", "osx", none_listed.clone(), None, false),
            ("nile", "Windows", none_listed, None, false),
            ("gog", "Windows", json!({ "manifest": {} }), None, false),
        ];
        for (runner, platform, info, manifest, queued) in cases {
            let rig = rig(FakeStores {
                install_info: info.clone(),
                redist_manifest: manifest.clone(),
                ..FakeStores::default()
            });
            let answer = block(rig.host.gog_redist_element(element(runner, "/g", platform)));
            assert_eq!(
                answer.unwrap().is_some(),
                queued,
                "{runner} {platform} {info} {manifest:?}"
            );
        }
    }

    #[test]
    fn a_redist_lookup_with_no_install_info_fails_and_is_not_none_needed() {
        let rig = rig(FakeStores::default());
        assert_eq!(
            block(rig.host.gog_redist_element(element("gog", "/g", "Windows"))),
            Err("gog_redist_queue_element:no-install-info".to_owned())
        );
    }

    #[test]
    fn a_steam_games_library_entry_is_found_by_its_app_id() {
        let home = FakeHome::new("downloads-host-steam-title-");
        let stores = crate::safety_dispatch::tests::five_stores(
            &home,
            "/games/gog/g1",
            "/games/sideload/s1",
        );
        // Through the production stores, which read the process's library owner.
        let title = |app: &str| {
            InstalledStores
                .game_info("steam", app)
                .map(|info| info["title"].clone())
        };
        let _turn = crate::steamlib_dispatch::tests::facade_turn();
        assert_eq!(title("440"), None);

        gamelib_steamlib::dispatch::facade::install_for_test(stores.steam.clone());
        assert_eq!(title("440"), Some(json!("Steam One")));
        assert_eq!(title("1"), None);
        gamelib_steamlib::dispatch::facade::reset_for_test();
    }

    #[test]
    fn a_title_is_the_librarys_and_an_empty_one_is_none() {
        let named = rig(FakeStores {
            game_info: Some(json!({ "title": "Beneath a Steel Sky" })),
            ..FakeStores::default()
        });
        assert_eq!(
            named.host.game_title("gog", "1"),
            Some("Beneath a Steel Sky".to_owned())
        );
        let empty = rig(FakeStores {
            game_info: Some(json!({ "title": "" })),
            ..FakeStores::default()
        });
        assert_eq!(empty.host.game_title("gog", "1"), None);
        assert_eq!(rig(FakeStores::default()).host.game_title("gog", "1"), None);
    }

    #[test]
    fn a_stale_gog_manifest_is_removed_and_a_missing_one_is_silent() {
        let rig = rig(FakeStores::default());
        let manifests = rig.home.root().join("gogdlConfig/heroic_gogdl/manifests");
        std::fs::create_dir_all(&manifests).unwrap();
        std::fs::write(manifests.join("1207658930"), b"{}").unwrap();
        std::fs::write(manifests.join("2"), b"{}").unwrap();
        rig.host.remove_gog_manifest("1207658930");
        assert!(!manifests.join("1207658930").exists());
        assert!(manifests.join("2").exists());
        rig.host.remove_gog_manifest("1207658930");
        assert!(rig.seen.lines().is_empty());
        std::fs::write(manifests.parent().unwrap().join("outside"), b"{}").unwrap();
        rig.host.remove_gog_manifest("../outside");
        assert!(manifests.parent().unwrap().join("outside").exists());
    }

    #[test]
    fn a_known_fixes_fetch_that_cannot_run_logs_why_and_releases_its_registrant() {
        let rig = rig(FakeStores {
            fetch_error: Some("not-ready".to_owned()),
            ..FakeStores::default()
        });
        rig.host.fetch_known_fixes("1207658930", "gog");
        for _ in 0..200 {
            if !rig.seen.lines().is_empty() {
                break;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        assert_eq!(
            rig.seen.lines(),
            vec!["Warning Known fixes fetch failed for 1207658930: not-ready".to_owned()]
        );
        assert!(rig.host.shutdown.drain(Duration::from_secs(2)).is_empty());
    }

    #[test]
    fn online_is_the_engines_flag() {
        assert!(rig(FakeStores::default()).host.online());
    }

    #[test]
    fn a_dialog_raises_the_main_window_first_and_then_pushes_the_error_frame() {
        let rig = rig(FakeStores::default());
        rig.host.dialog(Dialog {
            title: "Error".to_owned(),
            message: "it failed".to_owned(),
            buttons: Vec::new(),
        });
        rig.host.dialog(Dialog {
            title: "Error".to_owned(),
            message: "sign in".to_owned(),
            buttons: vec![DialogButton {
                text: "Sign in to Steam".to_owned(),
                action: Some("steamSignIn".to_owned()),
            }],
        });
        assert_eq!(
            rig.seen.lines(),
            vec![
                "raise".to_owned(),
                r#"showDialog ["Error","it failed","ERROR",null]"#.to_owned(),
                "raise".to_owned(),
                r#"showDialog ["Error","sign in","ERROR",[{"action":"steamSignIn","text":"Sign in to Steam"}]]"#
                    .to_owned(),
            ]
        );
    }

    #[test]
    fn a_notification_goes_to_the_shells_ui_except_in_game_mode() {
        let rig = rig(FakeStores::default());
        rig.host.notify("Game", "Installation Finished");
        let quiet = ShellHost {
            game_mode: true,
            ..rig.host.clone()
        };
        quiet.notify("Game", "Installation Finished");
        assert_eq!(
            rig.seen.lines(),
            vec![
                "notify Game|Installation Finished".to_owned(),
                "Info notify(): skipped \"Game\" (Steam Deck game mode)".to_owned(),
            ]
        );
    }

    #[test]
    fn queue_changed_sends_the_elements_and_the_state() {
        let seen: Arc<Seen> = Arc::default();
        let emitter = ShellEmitter::over(Arc::new(Pushes(Arc::clone(&seen))));
        emitter.queue_changed(
            &[element("gog", "/g", "Windows")],
            &[element("nile", "/h", "Windows")],
            QueueState::Running,
        );
        let pushed = seen.lines();
        assert_eq!(pushed.len(), 1);
        let args: Value = serde_json::from_str(
            pushed[0]
                .strip_prefix("changedDMQueueInformation ")
                .expect("the channel"),
        )
        .unwrap();
        assert_eq!(
            args,
            json!([[element("gog", "/g", "Windows").to_value()], "running"])
        );
    }

    #[test]
    fn game_status_sends_the_payload() {
        let seen: Arc<Seen> = Arc::default();
        let emitter = ShellEmitter::over(Arc::new(Pushes(Arc::clone(&seen))));
        let payload = json!({ "appName": "a", "runner": "gog", "status": "done" });
        emitter.game_status(Json::from(payload.clone()));
        assert_eq!(
            seen.lines(),
            vec![format!("gameStatusUpdate {}", json!([payload]))]
        );
    }
}
