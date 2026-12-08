//! The Tauri-free production port implementations (95-01).
//!
//! | Port | Production |
//! | --- | --- |
//! | [`BridgeStore`] | [`OwnerBridgeStore`]: the installed `gamelib_steamlib` owner's `steam_metadata` entry |
//! | [`PeScans`] | [`InProcessScans`]: `gamelib_scan::dispatch`, in process (D-17) |
//! | `InstallCm` | `gamelib_steaminstall::prod::ServicesInstallCm`, wired by the shell (nothing opened at build) |
//! | [`WineRunner`] | [`ProcWineRunner`]: `gamelib_wine`'s `run_wine_command`, through gamelib-proc's helper class |
//!
//! A Rust write touches only the `.bridge` sub-record of the entry (`set_metadata_subkey(app, "bridge",
//! ..)` and `remove_metadata_subkey`), never the whole `steam_metadata` entry (Pitfall 5): the entry's other
//! members are the sidecar's and the owner's.
//!
//! Secret hygiene (T-28-04): failures carry fixed codes; nothing is logged.

use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use gamelib_knownfix::ctx::KnownFixCtx;
use gamelib_knownfix::reader::read_known_fix_profile;
use gamelib_knownfix::types::Runner;
use gamelib_steaminstall::job::random_job_id;
use gamelib_steaminstall::plan::CancelToken;
use gamelib_steaminstall::redist::{download_shared_redist_with, RedistArgs};
use gamelib_steamlib::owner::Owner;
use gamelib_store::json::Json;
use gamelib_wine::ctx::WineCtx;
use gamelib_wine::wine_cmd::command::{run_wine_command, WineCommandArgs};
use gamelib_wine::wine_cmd::WineHost;
use serde_json::{json, Value};

use crate::ports::{BridgeStore, PeScans, RedistDownload, RedistOptIn, WineOutcome, WineRunner};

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
/// ended when the bound passes, when the run's token is cancelled, and when the app's shutdown token fires
/// (T-95.1-03). Nothing here spawns or kills by hand.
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
        if cancel.is_cancelled() {
            child.cancel();
        }
        let _listener = {
            let child = child.clone();
            cancel.on_cancel(move || child.cancel())
        };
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

#[cfg(test)]
mod tests {
    use super::*;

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
}
