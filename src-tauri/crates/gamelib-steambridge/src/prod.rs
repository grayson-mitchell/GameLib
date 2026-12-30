//! The Tauri-free production port implementations (95-01).
//!
//! | Port | Production |
//! | --- | --- |
//! | [`BridgeStore`] | [`OwnerBridgeStore`]: the installed `gamelib_steamlib` owner's `steam_metadata` entry |
//! | [`PeScans`] | [`InProcessScans`]: `gamelib_scan::dispatch`, in process (D-17) |
//! | `InstallCm` | `gamelib_steaminstall::prod::ServicesInstallCm`, wired by the shell (nothing opened at build) |
//! | [`WineRunner`] | [`ProcWineRunner`]: `gamelib_wine`'s `run_wine_command`, through gamelib-proc's helper class |
//! | [`DepotInstall`] | [`SteaminstallDepot`]: `gamelib_steaminstall::ops::dispatch("steaminstall_install")`, in process, on the context the shell provides per call (95.2-05, 95.2-17) |
//! | [`InstallLibrary`] | [`OwnerInstallLibrary`]: the owner's `bridge_installed` and `bridge_failed`, in process (95.2-05) |
//! | [`InstallSteps`] | [`InProcessSteps`]: the crate's own resolve, place and redist ops, in process (95.2-05) |
//! | [`MaintenanceDepot`] | [`SteaminstallMaintenance`]: the `gamelib-steaminstall` update context, estimate, delta and verify jobs, ACF read and free-disk read, called directly in process on the per-call context (95.3-05) |
//! | [`MaintenanceLibrary`] | [`OwnerMaintenanceLibrary`]: the owner's `update_state`, `update_invalidate` and `uninstall_observe`, in process (95.3-05) |
//! | [`Copies`] | [`CatalogCopies`]: the shell's per-call profile-language catalog (95.3-05) |
//! | [`HelperSpawner`] | [`ProcHelperSpawner`]: the native helper as a `gamelib-proc` helper-class spawn holding a Registrant (96-04) |
//! | [`HelperClock`] | [`SystemHelperClock`]: a monotonic clock, and a sleep taken in short slices that ends as soon as shutdown begins (96-13) |
//!
//! A Rust write touches only the `.bridge` sub-record of the entry (`set_metadata_subkey(app, "bridge",
//! ..)` and `remove_metadata_subkey`), never the whole `steam_metadata` entry (Pitfall 5): the entry's other
//! members are the sidecar's and the owner's.
//!
//! Secret hygiene (T-28-04): failures carry fixed codes; nothing is logged.

use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use gamelib_core::process::{BoxFuture, Pipe, PostExit, ProcSpec, SpecRunner};
use gamelib_core::shutdown::Shutdown;
use gamelib_engine::ctx::EngineCtx;
use gamelib_i18n::Catalog;
use gamelib_knownfix::ctx::KnownFixCtx;
use gamelib_knownfix::reader::read_known_fix_profile;
use gamelib_knownfix::types::Runner;
use gamelib_proc::spec::SpecProcRunner;
use gamelib_steaminstall::job::random_job_id;
use gamelib_steaminstall::plan::{CancelListener, CancelToken};
use gamelib_steaminstall::redist::{download_shared_redist_with, RedistArgs};
use gamelib_steaminstall::update::UpdateSettings;
use gamelib_steamlib::groups::AcfSource;
use gamelib_steamlib::owner::Owner;
use gamelib_steamlib::persist::PersistClass;
use gamelib_steamlib::session::BridgeFailedOp;
use gamelib_store::json::Json;
use gamelib_wine::ctx::WineCtx;
use gamelib_wine::wine_cmd::command::{run_wine_command, WineCommandArgs};
use gamelib_wine::wine_cmd::WineHost;
use serde_json::{json, Map, Value};
use tokio_util::sync::CancellationToken;

use crate::bottle::stop::{self as bottle_stop, StopAnswer};
use crate::bottle::{settle as bottle_settle, BottleFacts};
use crate::helper::ops::{ensure_guarded, ready_error_word};
use crate::helper::ports::{
    HelperClock, HelperExit, HelperSpawner, OnExit, OnLine, Slept, SpawnRequest,
};
use crate::helper::ready::EnsureAnswer as ReadyAnswer;
use crate::helper::secret::Secret;
use crate::helper::spawn::SpawnError;
use crate::install::ports::{DepotInstall, InstallLibrary, InstallSteps};
use crate::launch_exe::resolve_launch_exe;
use crate::maintenance::ports::{Copies, MaintenanceDepot, MaintenanceLibrary};
use crate::maintenance::uninstall::observe_roots;
use crate::place::{place_shim, PlaceArgs};
use crate::ports::{BridgeStore, PeScans, RedistDownload, RedistOptIn, WineOutcome, WineRunner};
use crate::redist::{self, RedistInstallArgs};
use crate::session::ports::{
    BottleControl, EnsureAnswer, HelperControl, RedistRun, SessionLibrary,
};
use crate::session::server_watch::off_runtime;

/// What a write answers when the owner is not installed yet.
pub const NOT_READY: &str = "steambridge:not-ready";

/// What a write answers when the owner refused it.
pub const STORE_WRITE: &str = "steambridge:store-write";

fn owner() -> Option<Owner> {
    gamelib_steamlib::dispatch::facade::current()
}

/// [`BridgeStore`] over the 89 owner (`gamelib_steamlib`) the shell installed. Before the owner is
/// installed every read answers absent.
pub struct OwnerBridgeStore;

impl BridgeStore for OwnerBridgeStore {
    fn bridge_record(&self, app_id: &str) -> Option<Value> {
        owner()?
            .metadata_entry(app_id)?
            .to_value()
            .get("bridge")
            .cloned()
    }

    fn replace_bridge_record(&self, app_id: &str, record: Option<Value>) -> Result<bool, String> {
        let owner = owner().ok_or_else(|| NOT_READY.to_string())?;
        if owner.metadata_entry(app_id).is_none() {
            return Ok(false);
        }
        match record {
            Some(record) => owner
                .set_metadata_subkey(app_id, "bridge", Json::from(record))
                .map_err(|_| STORE_WRITE.to_string()),
            None => owner
                .remove_metadata_subkey(app_id, "bridge")
                .map(|_| true)
                .map_err(|_| STORE_WRITE.to_string()),
        }
    }
}

/// What a scan answers for a path that is not valid UTF-8 (it cannot cross the scan's JSON arguments).
pub const NON_UTF8_PATH: &str = "steambridge:non-utf8-path";

/// [`PeScans`] over `gamelib_scan::dispatch`, called in process: no rustInvoke hop, no process and no wait
/// beyond the scan's own file reads (D-17).
pub struct InProcessScans;

fn utf8(path: &Path) -> Result<&str, String> {
    path.to_str().ok_or_else(|| NON_UTF8_PATH.to_string())
}

impl PeScans for InProcessScans {
    fn steam_api_imports(&self, exe: &Path, app_id: &str) -> Result<Value, String> {
        gamelib_scan::dispatch(
            "scan_steam_api_imports",
            &[json!({ "exePath": utf8(exe)?, "appId": app_id })],
        )
    }

    fn pe_imported_dlls(&self, exe: &Path) -> Result<Value, String> {
        gamelib_scan::dispatch("scan_pe_imported_dlls", &[json!({ "exePath": utf8(exe)? })])
    }

    fn contained_real(&self, path: &Path, root: &Path) -> Result<Value, String> {
        gamelib_scan::dispatch(
            "scan_contained_real",
            &[json!({ "path": utf8(path)?, "rootDir": utf8(root)? })],
        )
    }

    fn steam_drm(&self, exe: &Path) -> Result<Value, String> {
        gamelib_scan::dispatch("scan_steam_drm", &[json!({ "exePath": utf8(exe)? })])
    }

    fn steamstub_section(&self, exe: &Path) -> Result<Value, String> {
        gamelib_scan::dispatch(
            "scan_steamstub_section",
            &[json!({ "exePath": utf8(exe)? })],
        )
    }
}

/// What a wine step answers when the runtime cannot be started (a thread that would not start, a panic).
pub const WINE_RUNTIME: &str = "steambridge:wine-runtime";

/// Runs `fut` to completion on a current-thread runtime built for this one call. Called from a plain thread
/// it runs there; called from inside a tokio runtime (where `block_on` would panic) it runs on one fresh
/// thread that builds the runtime and is joined before this returns. The caller holds its own shutdown
/// registrant and the future carries its own bound, so no wait without a limit is added (the
/// `gamelib-steamlaunch` `block_on_local` shape).
fn block_on_local<F>(fut: F) -> Result<F::Output, &'static str>
where
    F: std::future::Future + Send,
    F::Output: Send,
{
    fn run<F: std::future::Future>(fut: F) -> Result<F::Output, &'static str> {
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .map_err(|_| WINE_RUNTIME)?;
        Ok(runtime.block_on(fut))
    }
    if tokio::runtime::Handle::try_current().is_err() {
        return run(fut);
    }
    std::thread::scope(|scope| {
        std::thread::Builder::new()
            .name("steambridge-block-on".into())
            .spawn_scoped(scope, move || run(fut))
            .map_err(|_| WINE_RUNTIME)?
            .join()
            .map_err(|_| WINE_RUNTIME)?
    })
}

/// [`WineRunner`] over `gamelib_wine::wine_cmd::command::run_wine_command`. Every spawn goes through the
/// wine context's `proc` seam (gamelib-proc's `SpecProcRunner`, helper class), so the child and its tree are
/// ended when the bound passes, when the run's token is cancelled (`forward_cancel` carries it to the child's
/// token), and when the app's shutdown token fires (T-95.1-03). Nothing here spawns or kills by hand.
///
/// The two providers are filled by the shell: the installed [`WineCtx`] (`None` before the shell's wine
/// context exists) and the [`WineHost`] facts (process environment, Darwin release). Building the runner
/// does no I/O.
pub struct ProcWineRunner {
    ctx: Box<dyn Fn() -> Option<Arc<WineCtx>> + Send + Sync>,
    host: Box<dyn Fn() -> WineHost + Send + Sync>,
}

impl ProcWineRunner {
    pub fn new(
        ctx: impl Fn() -> Option<Arc<WineCtx>> + Send + Sync + 'static,
        host: impl Fn() -> WineHost + Send + Sync + 'static,
    ) -> ProcWineRunner {
        ProcWineRunner {
            ctx: Box::new(ctx),
            host: Box::new(host),
        }
    }
}

/// Registers the forward of `cancel` to `child`, then checks `cancel`. The order matters: `on_cancel` neither adds
/// nor fires a listener on a token that is already cancelled, so checking first loses a cancel that lands between
/// the check and the registration (95.1-REVIEW WR-01). Registering first, a cancel before the registration is seen
/// by the check and one after it by the listener, so no cancel is lost, and a double cancel of `child` is harmless.
///
/// `between` runs between the two steps. It is the one point where a test can land a cancel deterministically;
/// production passes a no-op.
fn forward_cancel_with(
    cancel: &CancelToken,
    child: &CancellationToken,
    between: impl FnOnce(),
) -> CancelListener {
    let listener = {
        let child = child.clone();
        cancel.on_cancel(move || child.cancel())
    };
    between();
    if cancel.is_cancelled() {
        child.cancel();
    }
    listener
}

/// Forwards `cancel` to `child` for as long as the returned guard is held.
fn forward_cancel(cancel: &CancelToken, child: &CancellationToken) -> CancelListener {
    forward_cancel_with(cancel, child, || {})
}

impl WineRunner for ProcWineRunner {
    fn run(&self, command: &Value, bound: Duration, cancel: &CancelToken) -> WineOutcome {
        // A command that does not decode, or a wine context that does not exist yet, spawns nothing.
        let Ok(args) = serde_json::from_value::<WineCommandArgs>(command.clone()) else {
            return WineOutcome::default();
        };
        let Some(ctx) = (self.ctx)() else {
            return WineOutcome::default();
        };
        // One child token ends the child: the run's own cancel and the app's shutdown both reach it.
        let child = ctx.engine.shutdown.token().child_token();
        let _listener = forward_cancel(cancel, &child);
        let mut host = (self.host)();
        host.bound = Some(bound);
        host.cancel = Some(child);

        match block_on_local(async { run_wine_command(&ctx, args, &host).await }) {
            Ok(result) => WineOutcome {
                code: result.code,
                stdout: result.stdout,
                timed_out: result.timed_out,
                cancelled: result.cancelled,
            },
            Err(_) => WineOutcome::default(),
        }
    }
}

/// What a redist download answers when the install context is not installed yet.
pub const REDIST_NOT_READY: &str = "steambridge_redist_install:not-ready";

/// What a redist download answers when its arguments do not decode, or the install crate's plan failed.
pub const DOWNLOAD_FAILED: &str = "download-failed";

/// [`RedistDownload`] over `gamelib_steaminstall::redist::download_shared_redist_with`, called in process
/// against the install context the shell installed (D-17): no rustInvoke hop, and the install crate holds its
/// own `steaminstall` registrant and shutdown watch. The call blocks the op's worker thread, which is the
/// op's own thread. A `PlanError` carries a message that can name a path, so it is dropped for a fixed word
/// (T-28-04).
pub struct InProcessRedistDownload;

impl RedistDownload for InProcessRedistDownload {
    fn download(
        &self,
        args: &Value,
        cancel: &CancelToken,
        on_component: &dyn Fn(&str),
    ) -> Result<Value, String> {
        let args: RedistArgs =
            serde_json::from_value(args.clone()).map_err(|_| DOWNLOAD_FAILED.to_string())?;
        let ctx =
            gamelib_steaminstall::ctx::current().ok_or_else(|| REDIST_NOT_READY.to_string())?;
        download_shared_redist_with(&ctx, &args, cancel, &random_job_id, on_component)
            .map_err(|_| DOWNLOAD_FAILED.to_string())
    }
}

/// [`RedistOptIn`] over the known-fix reader: the game's tier-2 profile, local then bundled only, never a
/// downloaded one. The provider answers the shell's `KnownFixCtx` (`None` before it is installed, which reads
/// as "no opt-in").
pub struct KnownFixRedistOptIn {
    ctx: Box<dyn Fn() -> Option<Arc<KnownFixCtx>> + Send + Sync>,
}

impl KnownFixRedistOptIn {
    pub fn new(ctx: impl Fn() -> Option<Arc<KnownFixCtx>> + Send + Sync + 'static) -> Self {
        KnownFixRedistOptIn { ctx: Box::new(ctx) }
    }
}

impl RedistOptIn for KnownFixRedistOptIn {
    fn steam_shared_redists(&self, app_id: &str) -> Option<Value> {
        let ctx = (self.ctx)()?;
        read_known_fix_profile(&ctx, app_id, Runner::Steam)?.steam_shared_redists
    }
}

/// What an install port answers for an argument the crate refuses before it reaches the owner or an op.
pub const INSTALL_BAD_ARGS: &str = "steambridge:bad-args";

/// The install-crate context the shell hands the depot at every call (`None` before the boot).
type CtxProvider = Box<dyn Fn() -> Option<gamelib_steaminstall::ports::InstallCtx> + Send + Sync>;

/// [`DepotInstall`] over `gamelib_steaminstall::ops::dispatch("steaminstall_install", ..)`, in process. The
/// context comes from the shell at every call: the installed context with the catalog in the profile's language
/// (never the boot context directly, whose catalog is empty, 95.2-17 / WR-01); none answers the install crate's
/// own not-ready. The settings are the shell's install settings, read at every call so a changed Steam path is
/// seen by the next one.
pub struct SteaminstallDepot {
    ctx: CtxProvider,
    settings: Box<dyn Fn() -> UpdateSettings + Send + Sync>,
}

impl SteaminstallDepot {
    pub fn new(
        ctx: CtxProvider,
        settings: Box<dyn Fn() -> UpdateSettings + Send + Sync>,
    ) -> SteaminstallDepot {
        SteaminstallDepot { ctx, settings }
    }
}

impl DepotInstall for SteaminstallDepot {
    fn install(&self, args: Value) -> Result<Value, String> {
        let ctx = (self.ctx)();
        gamelib_steaminstall::ops::dispatch(
            "steaminstall_install",
            ctx.as_ref(),
            &(self.settings)(),
            &[args],
        )
    }
}

/// An app id as the owner takes it: one to ten ASCII digits.
fn numeric_app_id(app_id: &str) -> bool {
    (1..=10).contains(&app_id.len()) && app_id.bytes().all(|b| b.is_ascii_digit())
}

/// The title the owner has for `app_id`: the library entry's, else the metadata entry's. `None` with no owner or
/// when neither has one (an empty title counts as none). A metadata entry usually holds no title, so it is never
/// read alone.
fn known_title(app_id: &str) -> Option<String> {
    let titled = |entry: Option<Json>| -> Option<String> {
        entry?
            .to_value()
            .get("title")?
            .as_str()
            .map(str::to_string)
            .filter(|title| !title.is_empty())
    };
    let owner = owner()?;
    titled(owner.get(app_id)).or_else(|| titled(owner.metadata_entry(app_id)))
}

/// [`InstallLibrary`] over the 89 owner the shell installed, in process: the `steamlib_bridge_installed` and
/// `steamlib_bridge_failed` channel arms without the channel. A write carries the channel's own bounds (a numeric
/// app id, a path within [`gamelib_steamlib::dispatch::MAX_PATH_LEN`]) and the channel's persist class
/// (`Coalesced`). No owner answers [`NOT_READY`].
pub struct OwnerInstallLibrary;

impl InstallLibrary for OwnerInstallLibrary {
    fn bridge_installed(&self, app_id: &str, install_path: &str) -> Result<(), String> {
        if !numeric_app_id(app_id)
            || install_path.chars().count() > gamelib_steamlib::dispatch::MAX_PATH_LEN
        {
            return Err(INSTALL_BAD_ARGS.to_string());
        }
        let owner = owner().ok_or_else(|| NOT_READY.to_string())?;
        // An app with no entry stays absent (the reply's entry is None); that is the channel's answer too.
        owner.bridge_installed(app_id, install_path, PersistClass::Coalesced);
        Ok(())
    }

    fn bridge_failed(&self, app_id: &str, mark: bool) -> Result<(), String> {
        if !numeric_app_id(app_id) {
            return Err(INSTALL_BAD_ARGS.to_string());
        }
        let owner = owner().ok_or_else(|| NOT_READY.to_string())?;
        owner.bridge_failed(
            app_id,
            if mark {
                BridgeFailedOp::Mark
            } else {
                BridgeFailedOp::Clear
            },
        );
        Ok(())
    }

    fn title(&self, app_id: &str) -> Option<String> {
        known_title(app_id)
    }
}

/// [`MaintenanceDepot`] over the `gamelib-steaminstall` functions, called directly in process (95.3-05), never
/// through a `steaminstall_*` op name, so those channels and their route arms can be retired. The context comes
/// from the shell at every call: the installed context with the catalog in the profile's language (never the
/// boot context directly, whose catalog is empty, G-95.2-3 / Pitfall 2); none answers the install crate's own
/// not-ready in the reply shape each call has (`{ error }` for a context or an estimate, the error outcome for a
/// job, nothing for a read). The settings are read at every call, so a changed Steam path is seen by the next.
///
/// The cancel token is the caller's: the op that holds this port registers itself for `steaminstall_cancel`
/// (`track_op`), as the install op does, and passes its token in.
pub struct SteaminstallMaintenance {
    ctx: CtxProvider,
    settings: Box<dyn Fn() -> UpdateSettings + Send + Sync>,
}

impl SteaminstallMaintenance {
    pub fn new(
        ctx: CtxProvider,
        settings: Box<dyn Fn() -> UpdateSettings + Send + Sync>,
    ) -> SteaminstallMaintenance {
        SteaminstallMaintenance { ctx, settings }
    }
}

/// The reply a context or an estimate gives with no install context, and a job's outcome with none.
fn maintenance_not_ready_error() -> Value {
    json!({ "error": gamelib_steaminstall::ops::NOT_READY })
}

fn maintenance_not_ready_outcome() -> Value {
    json!({ "status": "error", "error": gamelib_steaminstall::ops::NOT_READY })
}

fn maintenance_bad_args_outcome() -> Value {
    json!({ "status": "error", "error": INSTALL_BAD_ARGS })
}

impl MaintenanceDepot for SteaminstallMaintenance {
    fn update_context(&self, app_id: &str) -> Value {
        match (self.ctx)() {
            Some(ctx) => {
                gamelib_steaminstall::estimate::resolve_bridge_update_context(&ctx, app_id)
            }
            None => maintenance_not_ready_error(),
        }
    }

    fn estimate(&self, args: Value, cancel: &CancelToken) -> Value {
        let Ok(args) = gamelib_steaminstall::estimate::EstimateArgs::decode(&args) else {
            return json!({ "error": INSTALL_BAD_ARGS });
        };
        match (self.ctx)() {
            Some(ctx) => gamelib_steaminstall::estimate::estimate_bridge_update_with(
                &ctx,
                &(self.settings)(),
                &args,
                cancel,
                &random_job_id,
            ),
            None => maintenance_not_ready_error(),
        }
    }

    fn download_depots(&self, args: Value, cancel: &CancelToken) -> Value {
        let Ok(args) =
            serde_json::from_value::<gamelib_steaminstall::bridge_ops::DownloadDepotsArgs>(args)
        else {
            return maintenance_bad_args_outcome();
        };
        match (self.ctx)() {
            Some(ctx) => {
                let out = gamelib_steaminstall::bridge_ops::download_depots_with(
                    &ctx,
                    &args,
                    cancel,
                    &random_job_id,
                );
                serde_json::to_value(&out).unwrap_or_else(|_| maintenance_bad_args_outcome())
            }
            None => maintenance_not_ready_outcome(),
        }
    }

    fn verify(&self, args: Value, cancel: &CancelToken) -> Value {
        let Ok(args) = serde_json::from_value::<gamelib_steaminstall::bridge_ops::VerifyArgs>(args)
        else {
            return maintenance_bad_args_outcome();
        };
        match (self.ctx)() {
            Some(ctx) => {
                let out = gamelib_steaminstall::bridge_ops::verify_installed_depots_with(
                    &ctx,
                    &args,
                    cancel,
                    &random_job_id,
                );
                serde_json::to_value(&out).unwrap_or_else(|_| maintenance_bad_args_outcome())
            }
            None => maintenance_not_ready_outcome(),
        }
    }

    fn installed_depots(&self, steamapps_dir: &str, app_id: &str) -> Option<Value> {
        let read = gamelib_steaminstall::location::read_acf_installed_depots(
            Path::new(steamapps_dir),
            app_id,
        )?;
        serde_json::to_value(read).ok()
    }

    fn disk_free_bytes(&self, path: &str) -> Option<f64> {
        let ctx = (self.ctx)()?;
        gamelib_steaminstall::update_info::disk_free_bytes(&ctx, Path::new(path))
    }

    fn default_steam_path(&self) -> String {
        (self.settings)().default_steam_path
    }
}

/// [`MaintenanceLibrary`] over the 89 owner the shell installed, in process: the `steamlib_update_state`,
/// `steamlib_update_invalidate` and `steamlib_uninstall_observe` arms without the channel. A write carries the
/// channel's own bounds before the owner is reached (a numeric app id; for the observation, `roots` decoded
/// strictly into the poll roots, each path within [`gamelib_steamlib::dispatch::MAX_PATH_LEN`], and a known
/// `source`). No owner answers [`NOT_READY`] to a write and nothing to a read.
pub struct OwnerMaintenanceLibrary;

impl MaintenanceLibrary for OwnerMaintenanceLibrary {
    fn update_state(&self, app_id: &str) -> Option<Value> {
        serde_json::to_value(owner()?.update_state(app_id)?).ok()
    }

    fn update_invalidate(&self, app_id: &str) -> Result<(), String> {
        if !numeric_app_id(app_id) {
            return Err(INSTALL_BAD_ARGS.to_string());
        }
        let owner = owner().ok_or_else(|| NOT_READY.to_string())?;
        owner.update_invalidate(app_id);
        Ok(())
    }

    fn uninstall_observe(
        &self,
        app_id: &str,
        source: &str,
        roots: &Value,
        bridge_authoritative: bool,
    ) -> Result<(), String> {
        let source = match source {
            "native" => AcfSource::Native,
            "bottle" => AcfSource::Bottle,
            "bridge" => AcfSource::Bridge,
            _ => return Err(INSTALL_BAD_ARGS.to_string()),
        };
        let roots = observe_roots(roots).ok_or_else(|| INSTALL_BAD_ARGS.to_string())?;
        if !numeric_app_id(app_id) {
            return Err(INSTALL_BAD_ARGS.to_string());
        }
        let owner = owner().ok_or_else(|| NOT_READY.to_string())?;
        owner.uninstall_observe(app_id, source, &roots, bridge_authoritative);
        Ok(())
    }
}

/// [`Copies`] over the catalog the shell hands at every call (the profile's language, G-95.2-3). With no
/// catalog (before the boot) every copy is its inline English default, the empty catalog's answer.
pub struct CatalogCopies {
    catalog: Box<dyn Fn() -> Option<Arc<Catalog>> + Send + Sync>,
}

impl CatalogCopies {
    pub fn new(
        catalog: impl Fn() -> Option<Arc<Catalog>> + Send + Sync + 'static,
    ) -> CatalogCopies {
        CatalogCopies {
            catalog: Box::new(catalog),
        }
    }

    fn catalog(&self) -> Arc<Catalog> {
        (self.catalog)().unwrap_or_default()
    }
}

impl Copies for CatalogCopies {
    fn t(&self, key: &str, default: &str, params: &Map<String, Value>) -> String {
        self.catalog().t(key, default, params)
    }

    fn t_unescaped(&self, key: &str, default: &str, params: &Map<String, Value>) -> String {
        self.catalog().t_unescaped(key, default, params)
    }
}

/// [`InstallSteps`] over this crate's own ops, run in process against the installed contexts: the TypeScript
/// reached each by a `steambridge_*` channel. Before the contexts exist each answers its not-ready word, or
/// nothing.
pub struct InProcessSteps;

impl InstallSteps for InProcessSteps {
    fn resolve_launch_exe(&self, app_id: &str) -> Option<String> {
        let ctx = crate::current()?;
        // A path that is not UTF-8 cannot be used as text: answer no exe, never a lossy wrong one.
        resolve_launch_exe(&ctx, app_id, false).and_then(|path| path.to_str().map(str::to_string))
    }

    fn place_shim(&self, args: &PlaceArgs) -> Value {
        match crate::current() {
            Some(ctx) => place_shim(&ctx, args).to_json(),
            None => json!({ "status": "error", "error": NOT_READY }),
        }
    }

    fn redist(&self, args: &RedistInstallArgs) -> Result<Value, String> {
        let ctx = redist::current().ok_or_else(|| REDIST_NOT_READY.to_string())?;
        redist::install_op_with(&ctx, args)
    }
}

/// The name the helper's task holds on the shutdown registry while its child lives (T-96-07).
pub const HELPER_REGISTRANT: &str = "steambridge-helper";

/// The most bytes `gamelib-proc` keeps of each pipe as a capture. The helper's output is streamed to its line
/// handler as it arrives; the capture is never read, so it is kept small.
const HELPER_CAPTURE_BYTES: usize = 64 * 1024;

/// [`HelperSpawner`] over `gamelib-proc`'s spec runner (D-02, the Rust shutdown convention).
///
/// The helper is a long-lived child, so it runs as a `SpawnClass::Helper` spawn: its own process group, a
/// `ChildSet` entry and a reaper, all of which `SpecProcRunner::run_streamed` owns. This port starts no process
/// itself and sends no signal itself: the entry's stop token (`cancel`) and the app's shutdown both end the run,
/// and `gamelib-proc` kills the group. The task holds a [`HELPER_REGISTRANT`] registrant on the shutdown
/// registry from before it is spawned until the child is gone and `on_exit` has run, so a quit waits for the
/// child's teardown (inside the one 5 s exit budget) rather than leaving it behind.
///
/// The task runs on the crate-owned runtime, built on the first spawn and never at boot. The helper dies with
/// GameLib, by design (D-07's helper half): nothing here detaches it.
///
/// Env is the inherited environment plus the request's additions: the helper needs the real HOME to find
/// Steam's own dylib (`helperSpawn.ts`). The post-exit read is [`PostExit::Drain`], a bounded one, so a
/// descendant that still holds a pipe can never keep the run, and so the Registrant, open without bound.
pub struct ProcHelperSpawner {
    shutdown: Shutdown,
}

impl ProcHelperSpawner {
    /// A spawner whose tasks register with `shutdown` (the app's, in the shell). Builds nothing and opens nothing.
    pub fn new(shutdown: Shutdown) -> ProcHelperSpawner {
        ProcHelperSpawner { shutdown }
    }
}

/// The `gamelib-proc` spec of one helper spawn. The request's env (the per-spawn launch secret, T-28-04) goes into
/// the spec's env and nowhere else; `ProcSpec`'s own `Debug` names the env's keys and redacts every value, so a spec
/// that reaches a log line, an error path or a failed assertion cannot carry the secret with it.
fn helper_spec(req: SpawnRequest, stop: CancellationToken) -> ProcSpec {
    let mut spec = ProcSpec::new(req.label, req.program.to_string_lossy().into_owned());
    spec.argv = req.argv;
    spec.env = req.env;
    spec.cwd = Some(req.cwd);
    spec.timeout = None;
    spec.max_buffer = HELPER_CAPTURE_BYTES;
    spec.cancel = Some(stop);
    spec.post_exit = PostExit::Drain;
    spec
}

impl HelperSpawner for ProcHelperSpawner {
    fn spawn(
        &self,
        req: SpawnRequest,
        on_line: OnLine,
        on_exit: OnExit,
        stop: CancellationToken,
    ) -> Result<(), &'static str> {
        // 96 IN-08: a helper file that is not there is answered here, before anything is built. The check is in the
        // production spawner, so a test rig's made-up path still reaches its script and boot does no file lookup.
        if !req.program.is_file() {
            return Err(SpawnError::HelperMissing.word());
        }
        let runtime = crate::helper::runtime::runtime().map_err(|_| "helper:no-runtime")?;

        let spec = helper_spec(req, stop);

        let registrant = self.shutdown.register(HELPER_REGISTRANT);
        runtime.spawn(async move {
            // Held until the child is gone and its exit has been reported.
            let _registrant = registrant;
            let output = SpecProcRunner.run_streamed(spec, on_line).await;
            on_exit(HelperExit {
                code: output.code,
                signal: output.signal,
            });
        });
        Ok(())
    }
}

/// The longest one slice of a [`SystemHelperClock`] sleep: shutdown is noticed within this, so a quit during the
/// 20 s READY wait or the 60 s Steam wait does not sit it out.
const CLOCK_SLICE: Duration = Duration::from_millis(50);

/// [`HelperClock`] over the real clock (96-13, the 96-07 carry-forward). `now_ms` is monotonic: milliseconds since
/// the clock was built, read from a [`std::time::Instant`], so the 1.5 s, 20 s and 60 s budgets (all measured as the
/// difference of two readings) cannot stretch or collapse when the wall clock steps (an NTP correction, a manual
/// change, a resync after sleep). Nothing needs an epoch, so none is offered. `sleep` waits in slices of at most
/// [`CLOCK_SLICE`] and answers [`Slept::ShuttingDown`] as soon as the app's shutdown token is cancelled, so no wait
/// of the helper's can outlast the exit budget. It starts nothing and holds nothing.
pub struct SystemHelperClock {
    shutdown: Shutdown,
    /// The monotonic origin `now_ms` counts from, captured at construction.
    origin: std::time::Instant,
}

impl SystemHelperClock {
    /// A clock that watches `shutdown` (the app's, in the shell), counting from now.
    pub fn new(shutdown: Shutdown) -> SystemHelperClock {
        SystemHelperClock {
            shutdown,
            origin: std::time::Instant::now(),
        }
    }
}

impl HelperClock for SystemHelperClock {
    fn now_ms(&self) -> u64 {
        u64::try_from(self.origin.elapsed().as_millis()).unwrap_or(u64::MAX)
    }

    fn sleep(&self, ms: u64) -> Slept {
        let token = self.shutdown.token();
        let deadline = std::time::Instant::now() + Duration::from_millis(ms);
        loop {
            if token.is_cancelled() {
                return Slept::ShuttingDown;
            }
            let left = deadline.saturating_duration_since(std::time::Instant::now());
            if left.is_zero() {
                return Slept::Done;
            }
            std::thread::sleep(left.min(CLOCK_SLICE));
        }
    }
}

// ---------------------------------------------------------------------------------------------
// The bridged launch session's in-process ports (96.2-10)
// ---------------------------------------------------------------------------------------------

/// What a session port answers when its own work could not run: the thread that was to run it did not start or was
/// lost. A fixed word, never a message.
pub const SESSION_THREAD: &str = "steambridge:session-thread";

/// What the ensure answers off macOS: nothing was spawned.
pub const SESSION_NOT_MACOS: &str = "steambridge:not-macos";

/// What the ensure answers when the readiness machine said ready and carried no usable port or secret.
pub const SESSION_READY_INCOMPLETE: &str = "steambridge:ready-incomplete";

/// The registrants the session's off-runtime port work holds on the shutdown registry while it runs.
const ENSURE_REGISTRANT: &str = "steambridge-session-ensure";
const KILL_REGISTRANT: &str = "steambridge-session-kill";
const STOP_REGISTRANT: &str = "steambridge-session-stop";
const SETTLE_CANCEL_REGISTRANT: &str = "steambridge-session-settle-cancel";

/// [`SessionLibrary`] over the 89 owner and the engine's selection registry, in process (96.2-10).
///
/// The session's flag is the owner's bridge-session set, the Rust registry's own (plan-time decision Q5): a sidecar EOF
/// empties the TypeScript set and leaves this one, so a session that outlives the sidecar keeps refusing a Mac Steam
/// restart. The `steamlib_bridge_failed` mark is the owner's own. The selection label and the clear go to the engine
/// context's registry directly (a lock and a log line, no engine op, so no thread is needed), looked up at the call so
/// the boot order does not matter. A missing owner or engine reads as nothing to do.
pub struct OwnerSessionLibrary {
    engine: Box<dyn Fn() -> Option<Arc<EngineCtx>> + Send + Sync>,
}

impl OwnerSessionLibrary {
    /// A library whose engine context is whatever `engine` answers at each call.
    pub fn new(
        engine: impl Fn() -> Option<Arc<EngineCtx>> + Send + Sync + 'static,
    ) -> OwnerSessionLibrary {
        OwnerSessionLibrary {
            engine: Box::new(engine),
        }
    }
}

impl SessionLibrary for OwnerSessionLibrary {
    fn mark_failed(&self, app_id: &str) -> BoxFuture<()> {
        if numeric_app_id(app_id) {
            if let Some(owner) = owner() {
                owner.bridge_failed(app_id, BridgeFailedOp::Mark);
            }
        }
        Box::pin(async {})
    }

    fn set_running(&self, app_id: &str, running: bool) {
        if let Some(owner) = owner() {
            // A refused appId (`None`) changes nothing; the session registry only ever holds numeric ones.
            let _ = owner.bridge_session(app_id, running);
        }
    }

    fn title(&self, app_id: &str) -> String {
        known_title(app_id).unwrap_or_else(|| app_id.to_string())
    }

    fn selection_label(&self, app_id: &str) -> Option<String> {
        let engine = (self.engine)()?;
        engine
            .registry
            .get_engine_selection(app_id)
            .map(|selection| selection.log_label())
    }

    fn clear_selection(&self, app_id: &str) -> BoxFuture<()> {
        if let Some(engine) = (self.engine)() {
            // Not the quiet clear: the op the TypeScript called answered the sidecar's own view in its reply, so the
            // change hook stayed quiet there. A clear the session makes has no reply to carry it, so the hook tells the
            // sidecar's view (`engineSelectionChanged`).
            engine
                .registry
                .clear_engine_selection(engine.log.as_deref(), app_id);
        }
        Box::pin(async {})
    }
}

/// The readiness machine's answer as the launch reads it. A ready or fallback-identity answer carries the helper entry's
/// own secret as a typed [`Secret`] (T-96-34); one that is not ready carries only its status word.
fn session_answer(answer: ReadyAnswer) -> EnsureAnswer {
    if !answer.ready {
        return EnsureAnswer::NotReady {
            status: answer.status.as_str().to_string(),
        };
    }
    match (
        answer.port,
        answer.secret.as_deref().and_then(Secret::from_minted_hex),
    ) {
        (Some(port), Some(secret)) => EnsureAnswer::Ready {
            status: answer.status,
            port,
            secret,
            cloud: answer.cloud,
        },
        _ => EnsureAnswer::Rejected(SESSION_READY_INCOMPLETE),
    }
}

/// One ensure call over the installed helper context, blocking: the readiness machine waits (up to 60 s for Steam), so
/// the caller runs it on a plain thread.
fn ensure_blocking(app_id: &str, offline: bool, game_running: bool) -> EnsureAnswer {
    let Some(ctx) = crate::helper::current() else {
        return EnsureAnswer::Rejected(crate::ops::NOT_READY);
    };
    if ctx.platform != "darwin" {
        return EnsureAnswer::Rejected(SESSION_NOT_MACOS);
    }
    if ctx.shutdown.token().is_cancelled() {
        return EnsureAnswer::Rejected(crate::ops::SHUTTING_DOWN);
    }
    match ensure_guarded(&ctx, app_id, offline, game_running) {
        Ok(answer) => session_answer(answer),
        Err(error) => EnsureAnswer::Rejected(ready_error_word(error)),
    }
}

/// [`HelperControl`] over the helper crate's own code, in process (96.2-10): the readiness ensure behind a fresh
/// other-session guard, and the per-appId stop, with no `rustInvoke` hop. The ensure waits for Steam, so it runs on a plain
/// OS thread of its own holding a registrant, and answers its future from there (never `spawn_blocking`, 96.1 CR-01).
/// Before the helper context is installed it is rejected `steambridge:not-ready`; once shutdown began,
/// `steambridge:shutting-down`.
pub struct ProdHelperControl {
    shutdown: Shutdown,
}

impl ProdHelperControl {
    /// A control whose blocking work registers with `shutdown` (the app's, in the shell).
    pub fn new(shutdown: Shutdown) -> ProdHelperControl {
        ProdHelperControl { shutdown }
    }
}

impl HelperControl for ProdHelperControl {
    fn ensure(&self, app_id: &str, offline: bool, game_running: bool) -> BoxFuture<EnsureAnswer> {
        let app_id = app_id.to_string();
        let work = off_runtime(&self.shutdown, ENSURE_REGISTRANT, move || {
            ensure_blocking(&app_id, offline, game_running)
        });
        Box::pin(async move { work.await.unwrap_or(EnsureAnswer::Rejected(SESSION_THREAD)) })
    }

    fn stop_cloud(&self, app_id: &str) -> BoxFuture<bool> {
        let stopped =
            crate::helper::current().is_some_and(|ctx| ctx.registry.stop_if_cloud_ready(app_id));
        Box::pin(async move { stopped })
    }

    fn stop(&self, app_id: &str) -> BoxFuture<bool> {
        // A lookup, a token cancel and no wait (the child's end runs through gamelib-proc), so it needs no thread.
        let stopped = crate::helper::current().is_some_and(|ctx| ctx.registry.stop(app_id));
        Box::pin(async move { stopped })
    }
}

/// [`BottleControl`] over the 96.1 stop and settle family, in process (96.2-10). Each call that reaches the engine (a
/// `wineserver -k`, the reap) runs on a plain OS thread of its own holding a registrant and answers its future from
/// there: the engine's synchronous dispatch answers `wrong-thread` on any thread with a runtime entered, a
/// `spawn_blocking` pool thread included (96.1 CR-01). The settle's schedule only arms a timer and answers at once.
/// Before the bottle context is installed every call is its own "nothing done" answer.
pub struct ProdBottleControl {
    shutdown: Shutdown,
}

impl ProdBottleControl {
    /// A control whose blocking work registers with `shutdown` (the app's, in the shell).
    pub fn new(shutdown: Shutdown) -> ProdBottleControl {
        ProdBottleControl { shutdown }
    }
}

impl BottleControl for ProdBottleControl {
    fn kill(&self, app_id: &str, facts: &BottleFacts, timeout_ms: u64) -> BoxFuture<bool> {
        let (app_id, facts) = (app_id.to_string(), facts.clone());
        let work = off_runtime(&self.shutdown, KILL_REGISTRANT, move || {
            crate::bottle::current()
                .is_some_and(|ctx| bottle_stop::kill(&ctx, &app_id, &facts, timeout_ms))
        });
        Box::pin(async move { work.await.unwrap_or(false) })
    }

    fn stop(&self, app_id: &str, facts: &BottleFacts) -> BoxFuture<StopAnswer> {
        let (app_id, facts) = (app_id.to_string(), facts.clone());
        let work = off_runtime(
            &self.shutdown,
            STOP_REGISTRANT,
            move || match crate::bottle::current() {
                Some(ctx) => bottle_stop::stop(&ctx, &app_id, &facts),
                None => StopAnswer::Refused(crate::ops::NOT_READY.to_string()),
            },
        );
        Box::pin(async move {
            work.await
                .unwrap_or_else(|_| StopAnswer::Refused(SESSION_THREAD.to_string()))
        })
    }

    fn settle_schedule(&self, app_id: &str, bottle: &str) -> bool {
        crate::bottle::current()
            .is_some_and(|ctx| bottle_settle::schedule(&ctx, app_id, bottle, None))
    }

    fn settle_cancel(&self, app_id: &str) -> BoxFuture<bool> {
        let app_id = app_id.to_string();
        let work = off_runtime(&self.shutdown, SETTLE_CANCEL_REGISTRANT, move || {
            crate::bottle::current().is_none_or(|ctx| bottle_settle::cancel(&ctx, &app_id))
        });
        Box::pin(async move { work.await.unwrap_or(false) })
    }
}

/// [`RedistRun`] over `redist::install_op`, in process (96.2-10): the launch's `{ appId, bottleSettings, allowLogon }` decoded as the op's own strict arguments and run over the installed redist context. It may run
/// for minutes (it downloads), so the launch calls it on a plain thread. An argument that does not decode answers
/// `steambridge:bad-args`; before the redist context is installed the op's own `steambridge_redist_install:not-ready`.
pub struct ProdRedistRun;

impl RedistRun for ProdRedistRun {
    fn run(&self, args: &Value) -> Result<Value, String> {
        let args: RedistInstallArgs =
            serde_json::from_value(args.clone()).map_err(|_| INSTALL_BAD_ARGS.to_string())?;
        redist::install_op(&args)
    }
}

// ---------------------------------------------------------------------------------------------
// The bridged wine launcher's output (96.2-10)
// ---------------------------------------------------------------------------------------------

/// The most `overlay_shim` lines one launch forwards to the launch log (`createShimLineForwarder`'s `maxLines`), before
/// the one "further lines suppressed" line.
pub const SHIM_LINES_MAX: usize = 50;

/// The longest forwarded line, in UTF-16 code units (`MAX_LINE`).
pub const SHIM_LINE_MAX_UNITS: usize = 512;

/// The longest unterminated tail kept between chunks, in UTF-16 code units (`MAX_PARTIAL`); a longer one is dropped.
const SHIM_PARTIAL_MAX_UNITS: usize = 4096;

/// The line the forwarder sends once, when the cap is reached.
pub const SHIM_SUPPRESSED_LINE: &str = "overlay_shim: further lines suppressed";

/// The shim's own trace lines out of the wine launcher's output, by the TypeScript rule (`createShimLineForwarder`,
/// `overlayWineLog.ts`): each complete line has its control characters (U+0000 to U+001F and U+007F) removed and is
/// trimmed; only a line that then starts with `overlay_shim` is kept; the first [`SHIM_LINES_MAX`] are handed on cut to
/// [`SHIM_LINE_MAX_UNITS`] UTF-16 units, and the first one past the cap is replaced by one fixed line. An unterminated
/// tail waits for the next chunk and is dropped when it passes [`SHIM_PARTIAL_MAX_UNITS`]. Nothing is read from or
/// written to disk here; the lines are what the caller logs (T-96.2-23).
#[derive(Debug, Default)]
pub struct ShimLineForwarder {
    partial: String,
    forwarded: usize,
    suppressed_sent: bool,
}

impl ShimLineForwarder {
    /// A forwarder that has seen nothing.
    pub fn new() -> ShimLineForwarder {
        ShimLineForwarder::default()
    }

    /// Takes one chunk of output and calls `on_line` for each line to forward, in order.
    pub fn push(&mut self, chunk: &str, mut on_line: impl FnMut(&str)) {
        self.partial.push_str(chunk);
        let mut parts: Vec<String> = self.partial.split('\n').map(str::to_string).collect();
        self.partial = parts.pop().unwrap_or_default();
        for raw in parts {
            self.handle(&raw, &mut on_line);
        }
        if self.partial.encode_utf16().count() > SHIM_PARTIAL_MAX_UNITS {
            self.partial.clear();
        }
    }

    fn handle(&mut self, raw: &str, on_line: &mut impl FnMut(&str)) {
        let cleaned = without_controls(raw);
        let line = cleaned.trim();
        if !line.starts_with("overlay_shim") {
            return;
        }
        if self.forwarded >= SHIM_LINES_MAX {
            if !self.suppressed_sent {
                self.suppressed_sent = true;
                on_line(SHIM_SUPPRESSED_LINE);
            }
            return;
        }
        self.forwarded += 1;
        on_line(cut_utf16(line, SHIM_LINE_MAX_UNITS));
    }
}

/// `raw` without its control characters (U+0000 to U+001F and U+007F), so a CR or a colour code never hides a line's start.
fn without_controls(raw: &str) -> String {
    raw.chars()
        .filter(|c| !matches!(*c, '\u{0}'..='\u{1f}' | '\u{7f}'))
        .collect()
}

/// `text` cut to at most `max` UTF-16 code units, never inside a character.
fn cut_utf16(text: &str, max: usize) -> &str {
    let mut units = 0;
    for (at, ch) in text.char_indices() {
        units += ch.len_utf16();
        if units > max {
            return &text[..at];
        }
    }
    text
}

/// How Wine begins its own messages.
const WINE_LINE_PREFIX: &str = "wine: ";

/// What Wine says when it hands an unhandled exception to its debugger.
const WINE_DEBUGGER_PHRASE: &str = "starting debugger";

/// Finds Wine's own crash line in the wine launcher's output (quick 261224-e7i). The text is Wine's own message when it
/// hands an unhandled exception to its debugger, such as `wine: Unhandled page fault on read access to ... (thread 00f4),
/// starting debugger...`.
///
/// A complete line, with its control characters removed and trimmed as [`ShimLineForwarder`] cleans one, is a hit when it
/// starts with `wine: ` and contains `starting debugger`. One unterminated tail is kept per pipe (the two pipes' halves are
/// never one line) and is dropped when it passes [`SHIM_PARTIAL_MAX_UNITS`]. After the hit nothing is kept and no work is
/// done. The line's text is never returned or stored: the answer is a `bool` (T-28-04).
#[derive(Default)]
pub struct CrashLineScanner {
    stdout: String,
    stderr: String,
    hit: bool,
}

impl CrashLineScanner {
    /// A scanner that has seen nothing.
    pub fn new() -> CrashLineScanner {
        CrashLineScanner::default()
    }

    /// Takes one chunk of `pipe`'s output. `true` exactly once, at the first crash line.
    pub fn push(&mut self, pipe: Pipe, chunk: &str) -> bool {
        if self.hit {
            return false;
        }
        let partial = match pipe {
            Pipe::Stdout => &mut self.stdout,
            Pipe::Stderr => &mut self.stderr,
        };
        partial.push_str(chunk);
        let mut rest = partial.as_str();
        while let Some((line, after)) = rest.split_once('\n') {
            if is_wine_crash_line(line) {
                self.hit = true;
                self.stdout = String::new();
                self.stderr = String::new();
                return true;
            }
            rest = after;
        }
        let read = partial.len() - rest.len();
        partial.drain(..read);
        if partial.encode_utf16().count() > SHIM_PARTIAL_MAX_UNITS {
            *partial = String::new();
        }
        false
    }
}

/// `true` for one complete line of output that is Wine's crash message.
fn is_wine_crash_line(raw: &str) -> bool {
    let cleaned = without_controls(raw);
    let line = cleaned.trim();
    line.starts_with(WINE_LINE_PREFIX) && line.contains(WINE_DEBUGGER_PHRASE)
}

/// The most bytes one launch's wine log keeps (`openOverlayWineLog`'s `maxBytes`).
pub const WINE_LOG_MAX_BYTES: u64 = 8 * 1024 * 1024;

/// The marker the log ends with when it reached its cap.
const WINE_LOG_TRUNCATED: &str = "\n[gamelib] wine log truncated at {} bytes\n";

/// A per-launch wine log the wine launcher's output is appended to: a regular file that is not a symlink, never more
/// than [`WINE_LOG_MAX_BYTES`] in all (the bytes already in it count), the last write a fixed truncation marker. A
/// failed open or write ends the log quietly: it is a diagnostic, and it never fails the launch (T-96.2-23).
pub struct BoundedWineLog {
    file: Option<std::fs::File>,
    written: u64,
    cap: u64,
}

impl BoundedWineLog {
    /// Opens `path` for appending (created, mode 0600, when missing). `None` for a path that is not absolute, that is a
    /// symlink or not a regular file, or that cannot be opened. On unix the final component is opened with `O_NOFOLLOW`
    /// (a link there fails the open, `ELOOP`) and `O_NONBLOCK` (a FIFO there fails or is refused, never waited on), and
    /// the opened file's own fstat must say regular file: nothing is checked by name first, so there is no window between
    /// a check and the open (D-11).
    pub fn open(path: &Path) -> Option<BoundedWineLog> {
        BoundedWineLog::open_capped(path, WINE_LOG_MAX_BYTES)
    }

    /// [`BoundedWineLog::open`] with another cap (a test's).
    pub fn open_capped(path: &Path, cap: u64) -> Option<BoundedWineLog> {
        if !path.is_absolute() {
            return None;
        }
        let mut options = std::fs::OpenOptions::new();
        options.append(true).create(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options
                .mode(0o600)
                .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK);
        }
        let file = options.open(path).ok()?;
        let meta = file.metadata().ok()?;
        if !meta.is_file() {
            return None;
        }
        Some(BoundedWineLog {
            file: Some(file),
            written: meta.len(),
            cap,
        })
    }

    /// Appends `text`, or as much as the cap leaves once the truncation marker's room is kept back, and then the marker.
    /// The cut is moved back to a character boundary, so the log never holds half a character before the marker. When
    /// the marker no longer fits under the cap (a cap smaller than it, or a file that already holds more than the cap
    /// less the marker), nothing is written: the bound wins over the marker.
    pub fn append(&mut self, text: &str) {
        use std::io::Write;
        // A file already at or past its cap gets nothing, the marker included: the bound is the file's, not this open's.
        if self.written >= self.cap {
            self.file = None;
            return;
        }
        let Some(file) = self.file.as_mut() else {
            return;
        };
        let marker = WINE_LOG_TRUNCATED.replace("{}", &self.cap.to_string());
        let marker_len = u64::try_from(marker.len()).unwrap_or(u64::MAX);
        // What `text` may take: the cap, less the marker that must still fit after it.
        let usable = self.cap.saturating_sub(marker_len);
        let len = u64::try_from(text.len()).unwrap_or(u64::MAX);
        let result = if self.written.saturating_add(len) > usable {
            let mut room = usize::try_from(usable.saturating_sub(self.written))
                .unwrap_or(0)
                .min(text.len());
            while room > 0 && !text.is_char_boundary(room) {
                room -= 1;
            }
            let r = if self.written > usable {
                Ok(())
            } else {
                file.write_all(&text.as_bytes()[..room])
                    .and_then(|()| file.write_all(marker.as_bytes()))
            };
            self.written = self.cap;
            self.file = None;
            r
        } else {
            self.written += len;
            file.write_all(text.as_bytes())
        };
        if result.is_err() {
            self.file = None;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Wine's message for an unhandled exception, as the launcher prints it.
    const CRASH: &str = "wine: Unhandled page fault on read access to 0000000000000010 at address 0000000140001234 (thread 00f4), starting debugger...";

    /// How many of `chunks`, fed in order to one scanner, are hits.
    fn hits(chunks: &[(Pipe, &str)]) -> usize {
        let mut scanner = CrashLineScanner::new();
        chunks
            .iter()
            .filter(|(pipe, chunk)| scanner.push(*pipe, chunk))
            .count()
    }

    #[test]
    fn a_crash_line_is_one_hit_however_it_arrives() {
        let err = Pipe::Stderr;
        let line = format!("{CRASH}\n");
        assert_eq!(hits(&[(err, &line)]), 1);
        let (first, second) = line.split_at(20);
        assert_eq!(hits(&[(err, first), (err, second)]), 1, "split over chunks");
        assert_eq!(hits(&[(err, &format!("{CRASH}\r\n"))]), 1, "CR LF");
        assert_eq!(hits(&[(err, &line), (err, &line)]), 1, "a second one");
        assert_eq!(hits(&[(err, &format!("{line}{line}"))]), 1, "in one chunk");
        assert_eq!(hits(&[(Pipe::Stdout, &line)]), 1, "either pipe");
    }

    #[test]
    fn other_output_is_no_hit_and_the_two_pipes_are_never_joined() {
        let err = Pipe::Stderr;
        for line in [
            "overlay_shim: hello\n",
            "[UnityMemory] Configuration Parameters - Can be set up in boot.config\n",
            "wine: configuration in '/h/bottle' has been updated.\n",
            "0024:err:seh wine: Unhandled page fault, starting debugger...\n",
            "log: said \"wine: ... starting debugger\"\n",
        ] {
            assert_eq!(hits(&[(err, line)]), 0, "{line}");
        }
        assert_eq!(hits(&[(err, CRASH)]), 0, "an unterminated line waits");
        let (first, second) = CRASH.split_at(20);
        assert_eq!(
            hits(&[(Pipe::Stdout, first), (err, &format!("{second}\n"))]),
            0
        );
    }

    #[test]
    fn a_tail_past_the_cap_is_dropped_and_a_later_crash_line_is_still_found() {
        let err = Pipe::Stderr;
        let mut scanner = CrashLineScanner::new();
        let long = "x".repeat(SHIM_PARTIAL_MAX_UNITS + 1);
        assert!(!scanner.push(err, "wine: "));
        assert!(!scanner.push(err, &long));
        assert!(scanner.stderr.is_empty(), "the tail is dropped");
        assert!(!scanner.push(err, "starting debugger\n"));
        assert!(scanner.push(err, &format!("{CRASH}\n")));
        assert!(
            scanner.stdout.is_empty() && scanner.stderr.is_empty(),
            "nothing is kept after the hit"
        );
    }

    #[test]
    fn the_cancel_forward_reaches_the_child_when_a_cancel_lands_between_its_two_steps() {
        let cancel = CancelToken::new();
        let child = CancellationToken::new();
        let _listener = forward_cancel_with(&cancel, &child, || cancel.cancel());
        assert!(
            child.is_cancelled(),
            "WR-01: a cancel between the forward's two steps never reached the child"
        );
    }

    #[test]
    fn the_cancel_forward_cancels_the_child_at_once_on_a_token_already_cancelled() {
        let cancel = CancelToken::new();
        cancel.cancel();
        let child = CancellationToken::new();
        let _listener = forward_cancel(&cancel, &child);
        assert!(child.is_cancelled());
    }

    #[test]
    fn the_cancel_forward_reaches_the_child_on_a_cancel_after_it_returns() {
        let cancel = CancelToken::new();
        let child = CancellationToken::new();
        let _listener = forward_cancel(&cancel, &child);
        assert!(!child.is_cancelled());
        cancel.cancel();
        assert!(child.is_cancelled());
    }

    #[test]
    fn the_install_library_answers_not_ready_before_the_owner_and_refuses_a_bad_id() {
        // No test of this crate installs an owner, so the facade is empty here.
        let lib = OwnerInstallLibrary;
        assert_eq!(lib.bridge_installed("70", "/g"), Err(NOT_READY.to_string()));
        assert_eq!(lib.bridge_failed("70", true), Err(NOT_READY.to_string()));
        assert_eq!(
            lib.bridge_installed("not-a-number", "/g"),
            Err(INSTALL_BAD_ARGS.to_string())
        );
        assert_eq!(
            lib.bridge_failed("", false),
            Err(INSTALL_BAD_ARGS.to_string())
        );
        assert_eq!(lib.title("70"), None);
    }

    fn no_context_maintenance() -> SteaminstallMaintenance {
        SteaminstallMaintenance::new(
            Box::new(|| None),
            Box::new(|| UpdateSettings {
                default_steam_path: "/steam".to_string(),
                steam_bottle: None,
            }),
        )
    }

    #[test]
    fn the_maintenance_depot_answers_each_calls_not_ready_shape_without_a_context() {
        let depot = no_context_maintenance();
        let cancel = CancelToken::new();
        let not_ready = gamelib_steaminstall::ops::NOT_READY;
        assert_eq!(depot.update_context("70"), json!({ "error": not_ready }));
        assert_eq!(
            depot.estimate(json!({ "appId": "70" }), &cancel),
            json!({ "error": not_ready })
        );
        let opts = json!({
            "os": "windows",
            "targetSteamappsDir": "/nonexistent/steamapps",
            "installdir": "Game"
        });
        assert_eq!(
            depot.download_depots(json!({ "appId": "70", "opts": opts }), &cancel),
            json!({ "status": "error", "error": not_ready })
        );
        assert_eq!(
            depot.verify(
                json!({ "appId": "70", "opts": opts, "installed": { "depots": [] } }),
                &cancel
            ),
            json!({ "status": "error", "error": not_ready })
        );
        assert_eq!(depot.disk_free_bytes("/nonexistent"), None);
        assert_eq!(depot.installed_depots("/nonexistent/steamapps", "70"), None);
        assert_eq!(depot.default_steam_path(), "/steam");
    }

    #[test]
    fn the_maintenance_depot_refuses_arguments_that_do_not_decode_with_a_fixed_word() {
        let depot = no_context_maintenance();
        let cancel = CancelToken::new();
        let bad = json!({ "status": "error", "error": INSTALL_BAD_ARGS });
        assert_eq!(depot.download_depots(json!({ "appId": 70 }), &cancel), bad);
        assert_eq!(depot.verify(json!([]), &cancel), bad);
        assert_eq!(
            depot.estimate(json!({ "appId": "70", "extra": true }), &cancel),
            json!({ "error": INSTALL_BAD_ARGS })
        );
    }

    #[test]
    fn the_maintenance_library_refuses_a_bad_write_before_the_owner_and_reads_nothing_without_one()
    {
        // No test of this crate installs an owner, so the facade is empty here.
        let lib = OwnerMaintenanceLibrary;
        assert_eq!(lib.update_state("70"), None);
        assert_eq!(lib.update_invalidate("70"), Err(NOT_READY.to_string()));
        assert_eq!(
            lib.update_invalidate("not-a-number"),
            Err(INSTALL_BAD_ARGS.to_string())
        );
        let roots = json!({ "steamRoot": "/steam", "bridgeSteamappsRoot": "/bridge" });
        assert_eq!(
            lib.uninstall_observe("70", "bridge", &roots, true),
            Err(NOT_READY.to_string())
        );
        for (app, source, roots) in [
            ("x", "bridge", roots.clone()),
            ("70", "elsewhere", roots.clone()),
            ("70", "bridge", json!({ "steamRoot": "/steam", "extra": 1 })),
            ("70", "bridge", json!({})),
        ] {
            assert_eq!(
                lib.uninstall_observe(app, source, &roots, false),
                Err(INSTALL_BAD_ARGS.to_string()),
                "{app} {source}"
            );
        }
    }

    #[test]
    fn the_catalog_copies_fall_back_to_the_inline_default_without_a_catalog() {
        let copies = CatalogCopies::new(|| None);
        let mut params = Map::new();
        params.insert("name".to_string(), json!("A & B"));
        assert_eq!(
            copies.t("no.such.key", "Updating {{name}}", &params),
            "Updating A &amp; B"
        );
        assert_eq!(
            copies.t_unescaped("no.such.key", "Updating {{name}}", &params),
            "Updating A & B"
        );
    }

    #[test]
    fn the_in_process_steps_answer_nothing_before_their_contexts_exist() {
        // The slots are process-wide; hold the redist turn and the bridge slot is only read.
        let _turn = crate::redist::SLOT_TURN
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        crate::redist::reset_for_test();
        let steps = InProcessSteps;
        let args: RedistInstallArgs = serde_json::from_value(json!({
            "appId": "70",
            "bottleSettings": { "wineCrossoverBottle": "steam-70" }
        }))
        .expect("args");
        assert!(steps.redist(&args).is_err());
    }

    #[test]
    fn in_process_scans_answer_the_scan_channels_json() {
        let dir = tempfile::tempdir().expect("temp dir");
        let exe = dir.path().join("Game.exe");
        std::fs::write(&exe, b"MZ not a real pe").expect("write");
        let wrapper = InProcessScans.steamstub_section(&exe).expect("answered");
        assert!(wrapper.get("drmWrapper").is_some(), "{wrapper}");
        let drm = InProcessScans.steam_drm(&exe).expect("answered");
        assert!(drm.get("cegMarkers").is_some(), "{drm}");
        let real = InProcessScans
            .contained_real(&exe, dir.path())
            .expect("answered");
        assert!(real.get("real").is_some(), "{real}");
        let imports = InProcessScans
            .steam_api_imports(&exe, "1000000")
            .expect("answered");
        assert!(imports.get("status").is_some(), "{imports}");
        let dlls = InProcessScans.pe_imported_dlls(&exe).expect("answered");
        assert!(dlls.get("names").is_some(), "{dlls}");
    }

    #[cfg(unix)]
    #[test]
    fn a_path_that_is_not_utf8_is_refused_with_a_fixed_word() {
        use std::ffi::OsStr;
        use std::os::unix::ffi::OsStrExt;
        let bad = Path::new(OsStr::from_bytes(b"/tmp/\xff.exe"));
        assert_eq!(
            InProcessScans.steam_drm(bad),
            Err(NON_UTF8_PATH.to_string())
        );
    }

    #[cfg(unix)]
    mod helper_spawner {
        use super::*;
        use gamelib_core::process::Pipe;
        use std::sync::mpsc;
        use std::time::{Duration, Instant};

        const WAIT: Duration = Duration::from_secs(15);

        /// The names the registry still holds, read without waiting (the zero budget returns at once). It
        /// cancels the registry's own token, which this spawner never watches, so use a fresh one per test.
        fn held(shutdown: &Shutdown) -> Vec<&'static str> {
            shutdown.drain(Duration::ZERO)
        }

        #[test]
        fn a_child_streams_its_lines_holds_a_registrant_while_it_lives_and_ends_once_on_stop() {
            let dir = tempfile::tempdir().expect("temp cwd");
            let shutdown = Shutdown::new();
            let spawner = ProcHelperSpawner::new(shutdown.clone());
            let (line_tx, line_rx) = mpsc::channel::<(Pipe, String)>();
            let (exit_tx, exit_rx) = mpsc::channel::<HelperExit>();
            let stop = CancellationToken::new();

            // A stand-in for the helper (never the real one, which is 96-16's): announce on stderr, then wait.
            let request = SpawnRequest {
                program: "/bin/sh".into(),
                argv: vec![
                    "-c".to_string(),
                    "echo \"[ts] LISTEN 127.0.0.1:40001 appid=9 mode=full\" >&2; exec sleep 60"
                        .to_string(),
                ],
                cwd: dir.path().to_path_buf(),
                env: vec![("GAMELIB_TEST_ENV".to_string(), "1".to_string())],
                label: "steam-bridge-helper",
            };
            spawner
                .spawn(
                    request,
                    Box::new(move |pipe, text| {
                        let _ = line_tx.send((pipe, text.to_string()));
                    }),
                    Box::new(move |exit| {
                        let _ = exit_tx.send(exit);
                    }),
                    stop.clone(),
                )
                .expect("spawns");

            let (pipe, text) = line_rx.recv_timeout(WAIT).expect("the stderr line arrives");
            assert_eq!(pipe, Pipe::Stderr);
            assert!(text.contains("LISTEN 127.0.0.1:40001 appid=9"), "{text}");

            assert_eq!(
                held(&shutdown),
                vec![HELPER_REGISTRANT],
                "one registrant while the child lives"
            );
            assert!(exit_rx.try_recv().is_err(), "the child is still running");

            stop.cancel();
            let exit = exit_rx.recv_timeout(WAIT).expect("the stop ends the child");
            assert_eq!(exit.code, None, "a killed child has no exit code");
            assert!(
                exit_rx.recv_timeout(Duration::from_millis(300)).is_err(),
                "on_exit runs once"
            );

            // The registrant drops right after on_exit returns.
            let started = Instant::now();
            while !held(&shutdown).is_empty() {
                assert!(
                    started.elapsed() < WAIT,
                    "the registrant was never released"
                );
                std::thread::sleep(Duration::from_millis(10));
            }
        }

        /// 96 IN-08: a bundled helper file that is not there answers at the spawn itself, with no run and no
        /// registrant. A directory at the path is not a file either.
        #[test]
        fn a_program_that_is_not_a_file_answers_helper_missing_and_holds_nothing() {
            let dir = tempfile::tempdir().expect("temp cwd");
            for program in [dir.path().join("no-such-helper"), dir.path().to_path_buf()] {
                let shutdown = Shutdown::new();
                let spawner = ProcHelperSpawner::new(shutdown.clone());
                let (exit_tx, exit_rx) = mpsc::channel::<HelperExit>();
                let request = SpawnRequest {
                    program,
                    argv: Vec::new(),
                    cwd: dir.path().to_path_buf(),
                    env: Vec::new(),
                    label: "steam-bridge-helper",
                };
                let answer = spawner.spawn(
                    request,
                    Box::new(|_, _| {}),
                    Box::new(move |exit| {
                        let _ = exit_tx.send(exit);
                    }),
                    CancellationToken::new(),
                );
                assert_eq!(answer, Err("helper:helper-missing"));
                assert!(held(&shutdown).is_empty(), "no registrant is held");
                // The exit callback was dropped unrun, so the channel is closed with nothing on it.
                assert_eq!(
                    exit_rx.recv_timeout(WAIT),
                    Err(mpsc::RecvTimeoutError::Disconnected),
                    "on_exit is never called"
                );
            }
        }

        #[test]
        fn a_child_that_exits_on_its_own_reports_its_code_and_releases_the_registrant() {
            let dir = tempfile::tempdir().expect("temp cwd");
            let shutdown = Shutdown::new();
            let spawner = ProcHelperSpawner::new(shutdown.clone());
            let (exit_tx, exit_rx) = mpsc::channel::<HelperExit>();
            let request = SpawnRequest {
                program: "/bin/sh".into(),
                argv: vec!["-c".to_string(), "exit 3".to_string()],
                cwd: dir.path().to_path_buf(),
                env: Vec::new(),
                label: "steam-bridge-helper",
            };
            spawner
                .spawn(
                    request,
                    Box::new(|_, _| {}),
                    Box::new(move |exit| {
                        let _ = exit_tx.send(exit);
                    }),
                    CancellationToken::new(),
                )
                .expect("spawns");
            let exit = exit_rx.recv_timeout(WAIT).expect("the child exits");
            assert_eq!(
                exit,
                HelperExit {
                    code: Some(3),
                    signal: None
                }
            );
            let started = Instant::now();
            while !held(&shutdown).is_empty() {
                assert!(
                    started.elapsed() < WAIT,
                    "the registrant was never released"
                );
                std::thread::sleep(Duration::from_millis(10));
            }
        }
    }

    #[test]
    fn the_system_clock_sleeps_in_slices_and_ends_at_once_on_a_cancelled_shutdown() {
        let shutdown = Shutdown::new();
        let clock = SystemHelperClock::new(shutdown.clone());
        let before = clock.now_ms();
        // Monotonic from construction, not an epoch: a wall-clock step cannot move it (WR-02).
        assert!(
            before < 5_000,
            "milliseconds since the clock was built: {before}"
        );
        let started = std::time::Instant::now();
        assert_eq!(clock.sleep(60), Slept::Done);
        assert!(started.elapsed() >= Duration::from_millis(60));
        assert!(clock.now_ms() >= before + 55);
        shutdown.token().cancel();
        let started = std::time::Instant::now();
        assert_eq!(clock.sleep(1_000), Slept::ShuttingDown);
        assert!(
            started.elapsed() < Duration::from_millis(100),
            "{:?}",
            started.elapsed()
        );
    }

    #[test]
    fn the_helper_spec_carries_the_secret_to_the_child_but_never_into_its_debug_form() {
        let secret = "5c".repeat(32);
        let request = SpawnRequest {
            program: std::path::PathBuf::from("/bundle/steam-bridge-helper"),
            argv: vec!["--appid".to_string(), "206060".to_string()],
            cwd: std::path::PathBuf::from("/state/206060"),
            env: vec![("GAMELIB_BRIDGE_SECRET".to_string(), secret.clone())],
            label: "steam-bridge-helper",
        };
        let spec = helper_spec(request, CancellationToken::new());
        assert_eq!(
            spec.env,
            [("GAMELIB_BRIDGE_SECRET".to_string(), secret.clone())],
            "the child still gets it"
        );
        for shown in [format!("{spec:?}"), format!("{spec:#?}")] {
            assert!(!shown.contains(&secret), "the secret leaked: {shown}");
            assert!(shown.contains("GAMELIB_BRIDGE_SECRET"));
        }
    }

    #[test]
    fn a_sleep_in_flight_wakes_when_shutdown_begins() {
        let shutdown = Shutdown::new();
        let clock = SystemHelperClock::new(shutdown.clone());
        let token = shutdown.token();
        let waker = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(120));
            token.cancel();
        });
        let started = std::time::Instant::now();
        assert_eq!(clock.sleep(20_000), Slept::ShuttingDown);
        assert!(started.elapsed() < Duration::from_secs(2));
        waker.join().expect("the waker ends");
    }

    fn forwarded(chunks: &[&str]) -> Vec<String> {
        let mut forwarder = ShimLineForwarder::new();
        let mut lines = Vec::new();
        for chunk in chunks {
            forwarder.push(chunk, |line| lines.push(line.to_string()));
        }
        lines
    }

    /// The TypeScript rule (`createShimLineForwarder`): control characters stripped, the line trimmed, only a line that
    /// starts `overlay_shim` kept, the tail of an unfinished line joined to the next chunk.
    #[test]
    fn the_shim_forwarder_keeps_only_cleaned_overlay_shim_lines_and_joins_split_chunks() {
        assert_eq!(
            forwarded(&[
                "wine: noise\n  overlay_shim: hel",
                "lo\u{1b}[0m \r\nnot overlay_shim\n"
            ]),
            ["overlay_shim: hello[0m"]
        );
        assert_eq!(
            forwarded(&["overlay_shim: tail with no newline"]),
            Vec::<String>::new()
        );
        assert_eq!(forwarded(&["\u{7}overlay_shim x\n"]), ["overlay_shim x"]);
    }

    #[test]
    fn the_shim_forwarder_cuts_a_line_at_512_units_and_the_51st_line_becomes_one_suppressed_line() {
        let long = format!("overlay_shim: {}\n", "é".repeat(600));
        let lines = forwarded(&[&long]);
        assert_eq!(lines.len(), 1);
        assert_eq!(lines[0].encode_utf16().count(), SHIM_LINE_MAX_UNITS);

        let many: String = (0..70).map(|n| format!("overlay_shim: {n}\n")).collect();
        let lines = forwarded(&[&many]);
        assert_eq!(lines.len(), SHIM_LINES_MAX + 1);
        assert_eq!(lines[SHIM_LINES_MAX], SHIM_SUPPRESSED_LINE);
        assert_eq!(lines[0], "overlay_shim: 0");
        assert_eq!(lines[SHIM_LINES_MAX - 1], "overlay_shim: 49");
    }

    #[test]
    fn the_shim_forwarder_drops_a_tail_that_never_ends_past_4096_units() {
        let mut forwarder = ShimLineForwarder::new();
        let mut lines = Vec::new();
        forwarder.push(&"x".repeat(5000), |l| lines.push(l.to_string()));
        forwarder.push("overlay_shim: after\n", |l| lines.push(l.to_string()));
        assert_eq!(lines, ["overlay_shim: after"]);
    }

    #[test]
    fn the_wine_log_appends_stops_at_its_cap_with_a_marker_and_refuses_a_symlink_or_a_relative_path(
    ) {
        let dir = tempfile::tempdir().expect("temp dir");
        let path = dir.path().join("206060-1.overlay.wine.log");
        // The marker ("\n[gamelib] wine log truncated at 60 bytes\n") is 42 bytes, so 18 bytes are left for the text.
        let mut log = BoundedWineLog::open_capped(&path, 60).expect("opens");
        log.append("hello ");
        log.append("world, and more text");
        log.append("never written");
        let text = std::fs::read_to_string(&path).expect("read");
        assert_eq!(
            text,
            "hello world, and m\n[gamelib] wine log truncated at 60 bytes\n"
        );
        assert!(
            text.len() <= 60,
            "the cap holds the marker too: {}",
            text.len()
        );

        // Bytes already there count against the cap.
        // The file holds 60 bytes; at a cap of 110 the text may take 67 less the 60 already there, then the marker.
        let mut again = BoundedWineLog::open_capped(&path, 110).expect("opens");
        again.append("xxxxxxxxxx");
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(text.contains("xxxxxxx\n[gamelib] wine log truncated at 110 bytes\n"));
        assert!(text.len() <= 110, "{}", text.len());

        // A multibyte character at the cut is dropped whole, never split.
        let wide = dir.path().join("wide.wine.log");
        let mut log = BoundedWineLog::open_capped(&wide, 60).expect("opens");
        log.append("12345678901234567\u{e9}");
        let text = std::fs::read_to_string(&wide).expect("valid UTF-8 up to the marker");
        assert_eq!(
            text,
            "12345678901234567\n[gamelib] wine log truncated at 60 bytes\n"
        );

        assert!(BoundedWineLog::open(Path::new("relative.log")).is_none());
        #[cfg(unix)]
        {
            let target = dir.path().join("target");
            std::fs::write(&target, "keep").unwrap();
            let link = dir.path().join("link.log");
            std::os::unix::fs::symlink(&target, &link).unwrap();
            assert!(
                BoundedWineLog::open(&link).is_none(),
                "a symlink is refused"
            );
            assert_eq!(std::fs::read_to_string(&target).unwrap(), "keep");
        }
        assert!(
            BoundedWineLog::open(dir.path()).is_none(),
            "a directory is not a log"
        );
    }

    #[cfg(unix)]
    #[test]
    fn a_planted_symlink_at_the_wine_log_is_never_followed_and_nothing_is_written_through_it() {
        let dir = tempfile::tempdir().expect("temp dir");
        let target = dir.path().join("outside.txt");
        std::fs::write(&target, "keep").unwrap();
        let link = dir.path().join("206060-1.wine.log");
        std::os::unix::fs::symlink(&target, &link).unwrap();
        assert!(
            BoundedWineLog::open(&link).is_none(),
            "the open fails on a link"
        );
        assert_eq!(std::fs::read_to_string(&target).unwrap(), "keep");
        // A link to a name that does not exist yet creates nothing at the target either.
        let missing = dir.path().join("created-through-a-link.txt");
        let dangling = dir.path().join("206060-2.wine.log");
        std::os::unix::fs::symlink(&missing, &dangling).unwrap();
        assert!(BoundedWineLog::open(&dangling).is_none());
        assert!(!missing.exists(), "no file was created through the link");
    }

    #[cfg(unix)]
    #[test]
    fn a_wine_log_that_is_a_directory_or_a_fifo_is_refused_without_waiting() {
        use std::os::unix::ffi::OsStrExt;
        use std::os::unix::fs::OpenOptionsExt;
        let dir = tempfile::tempdir().expect("temp dir");
        assert!(BoundedWineLog::open(dir.path()).is_none());
        let fifo = dir.path().join("206060-3.wine.log");
        let c_path = std::ffi::CString::new(fifo.as_os_str().as_bytes()).unwrap();
        // SAFETY: `c_path` is a valid NUL-terminated path that outlives the call.
        assert_eq!(unsafe { libc::mkfifo(c_path.as_ptr(), 0o600) }, 0);
        // No reader: the non-blocking write-open fails at once instead of waiting for one.
        assert!(BoundedWineLog::open(&fifo).is_none());
        // A reader: the open succeeds, and the opened file's own fstat says it is not a regular file.
        let _reader = std::fs::OpenOptions::new()
            .read(true)
            .custom_flags(libc::O_NONBLOCK)
            .open(&fifo)
            .expect("a non-blocking reader");
        assert!(BoundedWineLog::open(&fifo).is_none());
    }

    #[test]
    fn a_file_already_past_the_cap_gets_no_marker_and_no_bytes() {
        let dir = tempfile::tempdir().expect("temp dir");
        let path = dir.path().join("206060-4.overlay.wine.log");
        std::fs::write(&path, "x".repeat(100)).unwrap();
        for cap in [100, 60, 1] {
            let mut log = BoundedWineLog::open_capped(&path, cap).expect("opens");
            log.append("more");
            log.append("");
            assert_eq!(
                std::fs::read_to_string(&path).unwrap(),
                "x".repeat(100),
                "cap {cap}"
            );
        }
    }

    // -----------------------------------------------------------------------------------------
    // The session's in-process ports (96.2-10)
    // -----------------------------------------------------------------------------------------

    use crate::bottle::BottleCtx;
    use crate::ports::BridgeEngine;
    use gamelib_engine::bottles::registry::EngineSelection;
    use gamelib_engine::ctx::{EnginePaths, Platform};
    use std::sync::Mutex;

    const OWN_BOTTLE: &str = "GameLibSteamBridge-206060";

    /// A scripted engine that refuses any call made from a thread with a tokio runtime entered, as the shell's
    /// `dispatch_sync` does (`wrong-thread`, 96.1 CR-01), and records each op it answered.
    #[derive(Default)]
    struct StrictEngine {
        answered: Mutex<Vec<String>>,
    }

    impl BridgeEngine for StrictEngine {
        fn op(&self, op: &str, _args: Value) -> Result<Value, String> {
            if tokio::runtime::Handle::try_current().is_ok() {
                return Err(format!("{op}:wrong-thread"));
            }
            self.answered.lock().unwrap().push(op.to_string());
            match op {
                "engine_cx_resolve_bin_dir" => Ok(json!("/cx/bin")),
                "engine_bottle_kill_wineserver" => Ok(json!(true)),
                _ => Ok(json!(null)),
            }
        }
    }

    fn engine_over(root: &Path) -> Arc<EngineCtx> {
        Arc::new(EngineCtx::new(
            Arc::new(gamelib_store::host::StoreHost::new()),
            Arc::new(gamelib_core::clock::SystemClock),
            Platform::Linux,
            EnginePaths {
                app_folder: root.to_path_buf(),
                user_data: root.to_path_buf(),
                tools_path: root.join("tools"),
                user_home: root.join("home"),
                temp: root.join("temp"),
            },
            Shutdown::new(),
        ))
    }

    /// 96.2-10: the readiness machine's answer reaches the launch as a typed secret, only when it is ready with a port and
    /// a secret of the minted shape; anything else is a status word or a fixed rejection.
    #[test]
    fn the_session_answer_carries_a_typed_secret_only_for_a_ready_helper() {
        let minted = crate::helper::secret::new_secret().unwrap();
        let ready = |status, secret: Option<String>, port| ReadyAnswer {
            status,
            ready: true,
            port,
            secret,
            error: None,
            cloud: CloudVerdict::Ready {
                has_cloud: HasCloud::Yes,
            },
        };
        use crate::helper::cloud_sync::{CloudVerdict, HasCloud};
        use crate::helper::ready::ReadyStatus;
        match session_answer(ready(
            ReadyStatus::Ready,
            Some(minted.as_str().to_string()),
            Some(40123),
        )) {
            EnsureAnswer::Ready {
                status,
                port,
                secret,
                cloud,
            } => {
                assert_eq!(
                    cloud,
                    CloudVerdict::Ready {
                        has_cloud: HasCloud::Yes
                    }
                );
                assert_eq!(status, ReadyStatus::Ready);
                assert_eq!(port, 40123);
                assert_eq!(secret.as_str(), minted.as_str());
            }
            _ => panic!("a ready answer is Ready"),
        }
        match session_answer(ready(
            ReadyStatus::FallbackIdentity,
            Some(minted.as_str().to_string()),
            Some(1),
        )) {
            EnsureAnswer::Ready { status, .. } => assert_eq!(status, ReadyStatus::FallbackIdentity),
            _ => panic!("the identity fallback is ready too"),
        }
        for (secret, port) in [
            (None, Some(1)),
            (Some("not a secret".to_string()), Some(1)),
            (Some(minted.as_str().to_string()), None),
        ] {
            assert!(matches!(
                session_answer(ready(ReadyStatus::Ready, secret, port)),
                EnsureAnswer::Rejected(SESSION_READY_INCOMPLETE)
            ));
        }
        let waiting = ReadyAnswer {
            status: ReadyStatus::SteamNotRunning,
            ready: false,
            port: None,
            secret: None,
            error: Some("Steam is not running".to_string()),
            cloud: CloudVerdict::NOT_ASKED,
        };
        match session_answer(waiting) {
            EnsureAnswer::NotReady { status } => assert_eq!(status, "steam-not-running"),
            _ => panic!("a not-ready answer is NotReady"),
        }
    }

    /// 96.2-10: before the helper context is installed the ensure is rejected `steambridge:not-ready`, and a stop is a
    /// quiet no.
    #[test]
    fn the_production_helper_control_is_rejected_before_the_helper_context() {
        let _turn = crate::helper::SLOT_TURN
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        crate::helper::reset_for_test();
        let control = ProdHelperControl::new(Shutdown::new());
        block_on(async {
            assert!(matches!(
                control.ensure("206060", false, false).await,
                EnsureAnswer::Rejected(word) if word == crate::ops::NOT_READY
            ));
            assert!(!control.stop("206060").await);
        });
    }

    /// A current-thread runtime for the tests that hold a slot turn (a std guard may not be held across an await).
    fn block_on<T>(work: impl std::future::Future<Output = T>) -> T {
        tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .expect("a runtime")
            .block_on(work)
    }

    /// 96.2-10: the stop family runs over the installed bottle context, every engine call on a plain thread (the strict
    /// engine refuses a thread with a runtime entered), and each call is its own "nothing done" answer before the context.
    #[test]
    fn the_production_bottle_control_runs_the_stop_family_on_plain_threads_over_the_installed_context(
    ) {
        let _turn = crate::bottle::slot_turn();
        crate::bottle::reset_for_test();
        let control = ProdBottleControl::new(Shutdown::new());
        let facts = BottleFacts::default();
        block_on(async {
            assert!(!control.kill("206060", &facts, 1_000).await);
            assert_eq!(
                control.stop("206060", &facts).await,
                StopAnswer::Refused(NOT_READY.to_string())
            );
            assert!(!control.settle_schedule("206060", OWN_BOTTLE));
            assert!(control.settle_cancel("206060").await);

            let home = tempfile::tempdir().expect("temp home");
            std::fs::create_dir_all(gamelib_steaminstall::bridge_facts::bottle_dir(
                home.path(),
                OWN_BOTTLE,
            ))
            .unwrap();
            let engine = Arc::new(StrictEngine::default());
            crate::bottle::install_for_test(Arc::new(BottleCtx::new(
                engine.clone(),
                home.path().to_path_buf(),
                Shutdown::new(),
            )));
            assert!(
                control.kill("206060", &facts, 15_000).await,
                "the kill ran on a plain thread and the engine answered"
            );
            assert_eq!(control.stop("206060", &facts).await, StopAnswer::Stopped);
            assert!(
                engine
                    .answered
                    .lock()
                    .unwrap()
                    .iter()
                    .any(|op| op == "engine_bottle_kill_wineserver"),
                "the engine saw the kill"
            );
            // Another app's bottle is refused by the guard, with no engine call.
            assert!(!control.settle_schedule("206060", "GameLibSteamBridge-2060"));
            assert!(control.settle_schedule("206060", OWN_BOTTLE));
            assert!(
                control.settle_cancel("206060").await,
                "the pending settle is cancelled"
            );
        });
        crate::bottle::reset_for_test();
    }

    /// 96.2-10: the redist port decodes the op's own strict arguments, applies the per-game rule and waits for the context.
    #[test]
    fn the_production_redist_run_decodes_strictly_and_waits_for_its_context() {
        let _turn = crate::redist::SLOT_TURN
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        crate::redist::reset_for_test();
        assert_eq!(
            ProdRedistRun.run(&json!({ "appId": 206060 })),
            Err(INSTALL_BAD_ARGS.to_string())
        );
        assert_eq!(
            ProdRedistRun.run(&json!({ "appId": "206060", "bottleSettings": {}, "extra": 1 })),
            Err(INSTALL_BAD_ARGS.to_string())
        );
        let other = json!({ "appId": "206060",
            "bottleSettings": { "wineCrossoverBottle": "GameLibSteamBridge-2060" } });
        assert_eq!(
            ProdRedistRun.run(&other),
            Err("steambridge_redist_install:bad-args".to_string()),
            "another app's bottle is refused before any context"
        );
        let own = json!({ "appId": "206060",
            "bottleSettings": { "wineCrossoverBottle": OWN_BOTTLE }, "allowLogon": false });
        assert_eq!(
            ProdRedistRun.run(&own),
            Err(crate::ops::NOT_READY.to_string())
        );
    }

    /// 96.2-10: without an owner the library does nothing and reads the appId for a title; the selection label and the
    /// clear read the engine context's registry.
    #[tokio::test]
    async fn the_owner_session_library_reads_the_selection_and_does_nothing_without_an_owner() {
        let home = tempfile::tempdir().expect("temp home");
        let engine = engine_over(home.path());
        let lookup = engine.clone();
        let library = OwnerSessionLibrary::new(move || Some(lookup.clone()));
        let none = OwnerSessionLibrary::new(|| None);

        // No test of this crate installs an owner, so the facade is empty here.
        library.set_running("206060", true);
        library.mark_failed("206060").await;
        assert_eq!(library.title("206060"), "206060");

        assert_eq!(library.selection_label("206060"), None);
        assert!(engine.registry.set_engine_selection(
            None,
            "206060",
            EngineSelection::Crossover {
                reason: "auto".to_string(),
                crossover_build: Some("25.0.0".to_string()),
                bin_dir: "/cx/bin".to_string(),
            }
        ));
        assert_eq!(
            library.selection_label("206060").as_deref(),
            Some("engine=crossover build=25.0.0 reason=auto")
        );
        assert_eq!(none.selection_label("206060"), None);
        none.clear_selection("206060").await;
        assert!(engine.registry.get_engine_selection("206060").is_some());
        library.clear_selection("206060").await;
        assert_eq!(library.selection_label("206060"), None);
    }
}
