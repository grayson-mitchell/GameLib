//! The `bottle-stage` DrmStep of steamclient-layer (DRM) mode (`stageDrmBottle.ts`, Phase 97.1-08; Phase 56 plan 09, D-07,
//! D-11, D-21).
//!
//! Turns the title's own per-game bridge bottle into a DRM-mode bottle, idempotently, on every DRM launch:
//! 1. every GameLib shim `steam_api(64).dll` is put back to the game's own original, all or nothing
//!    ([`restore_drm_originals`]);
//! 2. `gamelib_bridge.cfg` and any Phase 52 forwarder `steamclient64.dll` are removed ([`remove_tcp_bridge_artifacts`]);
//! 3. the genuine Valve DLLs and the component's `lsteamclient.dll` and `steam.exe` are staged into
//!    `C:\Program Files (x86)\Steam\`, each through a same-directory temp file and a rename inside a resolved real parent
//!    ([`write_file_atomically`], [`parent_is_within_bottle`]);
//! 4. the four `HKCU` `ActiveProcess` registry values are written, current-user hive only (D-21).
//!
//! **Own bottle only (T-97.1-28).** The stage acts on `GameLibSteamBridge-<appId>` of the app it was asked about and on
//! nothing else: a bottle name that is not that, or a bottle directory that is not that bottle's folder, is refused before
//! any write. The TypeScript took any sanitised bottle name; this is the one place the Rust is stricter on purpose
//! (D-11's own-bottle check kept in use), recorded as a delta in `golden_drm_stage.rs`.
//!
//! **The DRM boundary (T-97.1-27).** Staging writes only the bottle's `drive_c/Program Files (x86)/Steam` folder and its
//! user registry. It never writes a file of a game install beyond putting the game's own original `steam_api(64).dll` back.
//!
//! Nothing here panics: every failure is `drm_step_error(BottleStage, cause)`.

use std::fs;
use std::path::{Path, PathBuf};

use gamelib_core::shutdown::Shutdown;
use gamelib_steaminstall::bridge_facts::{bridge_bottle_name_for, sanitize_bottle_name};
use serde_json::{json, Value};
use tokio_util::sync::CancellationToken;

use super::mode::{drm_step_error, DrmStep, DrmStepError};
use super::ports::{BottleProcPort, BottleTarget, DepotSelectPort, RegAddOutcome, WineRegPort};
use super::registry::{
    build_drm_registry_commands, drm_registry_mismatches, drm_registry_staged_in_user_reg,
    DRM_COMPONENT_FILES, DRM_HELPER_WIN, DRM_REG_ADD_RETRIES, DRM_REG_ADD_TIMEOUT_MS,
    DRM_STEAMCLIENT64_WIN, DRM_STEAM_DIR_SEGMENTS, DRM_STEAM_DIR_WIN, DRM_VALVE_FILES,
    MAX_USER_REG_BYTES,
};
use super::restore::{
    bottle_host_to_win_path, read_head_capped, remove_tcp_bridge_artifacts, restore_drm_originals,
    walk_runtime_dlls, WalkCtx,
};
use super::stage_log::{iso_from_ms, open_stage_wine_log, StageWineLog};
use crate::clone::fs::sha256_file;
use crate::originals::{parent_is_within_bottle, write_file_atomically};
use crate::walk::is_contained_within;

/// The name a stage in flight is registered under with the shutdown registry, for exactly its duration.
pub const STAGE_REGISTRANT: &str = "steambridge-drm";

/// The most a staged source may be (`MAX_SOURCE_BYTES`).
const MAX_SOURCE_BYTES: u64 = 256 * 1024 * 1024;

/// What a stage is asked to do (`StageDrmBottleInput`, with the bottle's directory resolved by the caller).
#[derive(Debug, Clone)]
pub struct StageInput {
    /// The app id: digits only.
    pub app_id: String,
    /// The bottle's name: exactly `GameLibSteamBridge-<appId>`.
    pub bottle_name: String,
    /// The bottle's directory: `<CrossOver Bottles>/<bottle_name>`.
    pub bottle_dir: PathBuf,
    /// The settings the wine `reg add` runs with (`GameSettings`).
    pub settings: Value,
    /// The clone runner's `bin` directory whose `wineserver` ends the stage's own session; `None` takes CrossOver's.
    pub runner_bin_dir: Option<PathBuf>,
    pub exe_path: PathBuf,
    pub install_root: PathBuf,
    pub installdir: String,
    /// The genuine Valve client's ready directory.
    pub valve_client_dir: PathBuf,
    /// The `lsteamclient` component's directory.
    pub component_dir: PathBuf,
    /// Gap 11: extra exe dirs (the Unreal Shipping exe) whose TCP artifacts are cleaned.
    pub extra_exe_dirs: Vec<PathBuf>,
    /// The `defaultSteamPath` setting the depot select of a missing original reads.
    pub default_steam_path: Option<String>,
    /// The DRM trace root the stage's wine log is opened under (`<appFolder>/steam-bridge/drm/trace`); `None` writes none.
    pub stage_log_dir: Option<PathBuf>,
}

/// What a stage runs over: its effect ports, the caller's cancel, the shutdown registry and its two numbers.
pub struct StageCtx<'a> {
    /// The wine `reg add` of the game's own bottle.
    pub wine: &'a dyn WineRegPort,
    /// The bottle's processes for the timeout log, and the end of the stage's own session.
    pub procs: &'a dyn BottleProcPort,
    /// The depot download of a missing original.
    pub depot: &'a dyn DepotSelectPort,
    /// The caller's cancel (`AbortSignal`): a cancelled token before a step is the `aborted` refusal.
    pub cancel: &'a CancellationToken,
    /// The shutdown registry: the stage holds a [`STAGE_REGISTRANT`] registrant for exactly its duration.
    pub shutdown: &'a Shutdown,
    /// The time the stage reads (milliseconds since the epoch): the stage wine log's name and stamps. Production is the
    /// wall clock.
    pub clock: &'a (dyn Fn() -> u64 + Sync),
    /// The bound of one `reg add` ([`DRM_REG_ADD_TIMEOUT_MS`] in production).
    pub reg_timeout_ms: u64,
}

impl<'a> StageCtx<'a> {
    /// The production bound over the ports: the 15 s `reg add`.
    pub fn new(
        wine: &'a dyn WineRegPort,
        procs: &'a dyn BottleProcPort,
        depot: &'a dyn DepotSelectPort,
        cancel: &'a CancellationToken,
        shutdown: &'a Shutdown,
        clock: &'a (dyn Fn() -> u64 + Sync),
    ) -> StageCtx<'a> {
        StageCtx {
            wine,
            procs,
            depot,
            cancel,
            shutdown,
            clock,
            reg_timeout_ms: DRM_REG_ADD_TIMEOUT_MS,
        }
    }
}

/// What a stage did (`StageDrmBottleOk`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StageOk {
    pub steam_dir_host: PathBuf,
    pub steam_dir_win: String,
    pub helper_host_path: PathBuf,
    pub helper_win_path: String,
    pub steam_client64_win_path: String,
    pub restored: Vec<String>,
    pub removed: Vec<String>,
    pub foreign_steam_client_left: Vec<String>,
    pub staged: Vec<String>,
    pub registry_written: bool,
}

impl StageOk {
    /// The answer in the recorder's shape (`{ status: "ok", .. }`, camelCase), as the goldens hold it.
    pub fn to_json(&self) -> Value {
        json!({
            "status": "ok",
            "steamDirHost": self.steam_dir_host,
            "steamDirWin": self.steam_dir_win,
            "helperHostPath": self.helper_host_path,
            "helperWinPath": self.helper_win_path,
            "steamClient64WinPath": self.steam_client64_win_path,
            "restored": self.restored,
            "removed": self.removed,
            "foreignSteamClientLeft": self.foreign_steam_client_left,
            "staged": self.staged,
            "registryWritten": self.registry_written,
        })
    }
}

fn fail(cause: &str) -> DrmStepError {
    drm_step_error(DrmStep::BottleStage, cause)
}

fn aborted() -> DrmStepError {
    fail("aborted")
}

/// `lstat`, `None` for anything that cannot be read.
fn lstat(path: &Path) -> Option<fs::Metadata> {
    fs::symlink_metadata(path).ok()
}

/// A source is a regular, non-link, non-empty, bounded file starting `MZ` (`sourceOk`).
fn source_ok(path: &Path) -> bool {
    let Some(meta) = lstat(path) else {
        return false;
    };
    if meta.file_type().is_symlink() || !meta.is_file() {
        return false;
    }
    if meta.len() == 0 || meta.len() > MAX_SOURCE_BYTES {
        return false;
    }
    read_head_capped(path, 2).is_some_and(|head| head == b"MZ")
}

/// Both files were read and their sha256 match. Two files that both cannot be read are not the same content: the stage must
/// not skip a file it could not compare.
fn same_content(a: &Path, b: &Path) -> bool {
    matches!((sha256_file(a), sha256_file(b)), (Ok(a), Ok(b)) if a == b)
}

/// The stage's whole answer: the bottle staged, or the cause it was not.
pub type StageAnswer = Result<StageOk, DrmStepError>;

/// `stageDrmBottle`: stages a DRM-mode bottle from the title's existing bridge bottle. Never panics; every failure is a
/// `bottle-stage` [`DrmStepError`].
pub async fn stage_drm_bottle(ctx: &StageCtx<'_>, input: &StageInput) -> StageAnswer {
    // In flight from here to the answer, and no longer. Once shutdown has started no new work begins.
    let _registrant = ctx.shutdown.register(STAGE_REGISTRANT);
    if ctx.shutdown.token().is_cancelled() {
        return Err(aborted());
    }

    // 1. Validate (no writes).
    if input.app_id.is_empty() || !input.app_id.bytes().all(|b| b.is_ascii_digit()) {
        return Err(fail("invalid appId"));
    }
    let Some(name) = sanitize_bottle_name(&input.bottle_name) else {
        return Err(fail("invalid bottle name"));
    };
    // T-97.1-28: the game's own bottle, and nothing else.
    if bridge_bottle_name_for(&input.app_id).as_deref() != Some(name)
        || input.bottle_dir.file_name().and_then(|n| n.to_str()) != Some(name)
    {
        return Err(fail("bottle is not the app's own bridge bottle"));
    }
    let bottle_dir = crate::walk::lexical_resolve(&input.bottle_dir);
    let drive_c = bottle_dir.join("drive_c");
    let exe_path = crate::walk::lexical_resolve(&input.exe_path);
    let install_root = crate::walk::lexical_resolve(&input.install_root);
    let is_exe = exe_path
        .to_string_lossy()
        .to_ascii_lowercase()
        .ends_with(".exe");
    if !is_contained_within(&drive_c, &exe_path) || !is_exe {
        return Err(fail("exe outside bottle drive_c"));
    }
    if !is_contained_within(&drive_c, &install_root) {
        return Err(fail("install root outside bottle drive_c"));
    }
    let extra_exe_dirs: Vec<PathBuf> = input
        .extra_exe_dirs
        .iter()
        .map(|d| crate::walk::lexical_resolve(d))
        .collect();
    if extra_exe_dirs
        .iter()
        .any(|d| !is_contained_within(&drive_c, d))
    {
        return Err(fail("extra exe dir outside bottle drive_c"));
    }
    if ctx.cancel.is_cancelled() {
        return Err(aborted());
    }

    // 2. Steam dir pre-checks (no writes).
    let pf86 = drive_c.join(DRM_STEAM_DIR_SEGMENTS[0]);
    match lstat(&pf86) {
        Some(meta) if meta.is_dir() && !meta.file_type().is_symlink() => {}
        _ => {
            return Err(fail(
                "bottle is not a 64-bit prefix (no Program Files (x86))",
            ))
        }
    }
    let steam_dir_host = pf86.join(DRM_STEAM_DIR_SEGMENTS[1]);
    let steam_stat = lstat(&steam_dir_host);
    if let Some(meta) = &steam_stat {
        if meta.file_type().is_symlink() || !meta.is_dir() {
            return Err(fail("Steam dir is a symlink or not a directory"));
        }
        if !real_inside(&drive_c, &steam_dir_host) {
            return Err(fail("Steam dir resolves outside bottle drive_c (symlink)"));
        }
        if lstat(&steam_dir_host.join("steamui.dll")).is_some() {
            return Err(fail(
                "bottle has a Steam client install (steamui.dll); refusing to overwrite it",
            ));
        }
    }

    // 3. Source pre-checks (no writes). The shas are not re-verified here: the Valve fetch checked the files against the
    // manifest's sha2 and the component install checked its own against their pins.
    let sources: Vec<(&str, PathBuf)> = DRM_VALVE_FILES
        .iter()
        .map(|n| (*n, input.valve_client_dir.join(n)))
        .chain(
            DRM_COMPONENT_FILES
                .iter()
                .map(|n| (*n, input.component_dir.join(n))),
        )
        .collect();
    for (file, src) in &sources {
        if !source_ok(src) {
            return Err(fail(&format!(
                "source {file} missing or not a regular PE file"
            )));
        }
    }

    // 4. Originals and cleanup: the first mutation, after every pre-check.
    if ctx.cancel.is_cancelled() {
        return Err(aborted());
    }
    let walk = WalkCtx {
        app_id: &input.app_id,
        bottle_dir: &bottle_dir,
        exe_path: &exe_path,
        install_root: &install_root,
        installdir: &input.installdir,
        default_steam_path: input.default_steam_path.as_deref(),
        depot: ctx.depot,
        cancel: ctx.cancel,
    };
    let restored = restore_drm_originals(&walk).await.map_err(|c| fail(&c))?;
    let runtime_dll_paths: Vec<PathBuf> = walk_runtime_dlls(&walk)
        .into_iter()
        .map(|d| d.path)
        .collect();
    let cleaned = remove_tcp_bridge_artifacts(&walk, &runtime_dll_paths, &extra_exe_dirs)
        .map_err(|c| fail(&c))?;

    // 5. Stage files.
    if ctx.cancel.is_cancelled() {
        return Err(aborted());
    }
    if steam_stat.is_none() && fs::create_dir(&steam_dir_host).is_err() {
        return Err(fail("could not create the Steam folder"));
    }
    if !real_inside(&drive_c, &steam_dir_host) {
        return Err(fail("Steam dir resolves outside bottle drive_c (symlink)"));
    }
    let mut staged: Vec<String> = Vec::new();
    for (file, src) in &sources {
        let dest = steam_dir_host.join(file);
        if bottle_host_to_win_path(&bottle_dir, &dest).as_deref()
            != Some(&format!("{DRM_STEAM_DIR_WIN}\\{file}"))
        {
            return Err(fail("staged path not under drive_c"));
        }
        let dst = lstat(&dest);
        if let Some(meta) = &dst {
            if meta.file_type().is_symlink() || !meta.is_file() {
                return Err(fail(&format!(
                    "staged target {file} is a symlink or not a file"
                )));
            }
        }
        if let Some(meta) = &dst {
            let same_size = lstat(src).is_some_and(|s| s.len() == meta.len());
            if same_size && same_content(&dest, src) {
                continue;
            }
        }
        if !parent_is_within_bottle(&bottle_dir, &dest) {
            return Err(fail(&format!(
                "stage {file} failed: a folder resolves outside the bottle"
            )));
        }
        if write_file_atomically(src, &dest).is_err() {
            return Err(fail(&format!("stage {file} failed")));
        }
        staged.push((*file).to_string());
    }

    // 6. Registry (D-07, D-21): HKCU only.
    let target = BottleTarget {
        app_id: input.app_id.clone(),
        bottle_name: name.to_string(),
        bottle_dir: bottle_dir.clone(),
        settings: input.settings.clone(),
        runner_bin_dir: input.runner_bin_dir.clone(),
    };
    let registry_written = stage_registry(ctx, input, &target).await?;

    Ok(StageOk {
        steam_dir_host: steam_dir_host.clone(),
        steam_dir_win: DRM_STEAM_DIR_WIN.to_string(),
        helper_host_path: steam_dir_host.join("steam.exe"),
        helper_win_path: DRM_HELPER_WIN.to_string(),
        steam_client64_win_path: DRM_STEAMCLIENT64_WIN.to_string(),
        restored,
        removed: cleaned.removed,
        foreign_steam_client_left: cleaned.foreign_steam_client_left,
        staged,
        registry_written,
    })
}

/// `isContainedWithin(realpath(root), realpath(path))`: `path` resolves, through every link, strictly inside `root`.
fn real_inside(root: &Path, path: &Path) -> bool {
    match (fs::canonicalize(root), fs::canonicalize(path)) {
        (Ok(root), Ok(path)) => is_contained_within(&root, &path),
        _ => false,
    }
}

/// Appends to the stage log when one is open.
fn sink_write(sink: &mut Option<StageWineLog>, text: &str) {
    if let Some(log) = sink.as_mut() {
        log.write(text);
    }
}

/// The registry half of the stage: skipped when `user.reg` already holds all four values, else the four `reg add` calls,
/// bounded and retried once on a fresh wine session when one times out. `Ok(true)` when they were written.
async fn stage_registry(
    ctx: &StageCtx<'_>,
    input: &StageInput,
    target: &BottleTarget,
) -> Result<bool, DrmStepError> {
    let user_reg = target.bottle_dir.join("user.reg");
    let reg_stat = lstat(&user_reg);
    let body = reg_stat
        .as_ref()
        .filter(|m| m.is_file() && m.len() <= MAX_USER_REG_BYTES as u64)
        .and_then(|_| fs::read(&user_reg).ok())
        .map(|bytes| String::from_utf8_lossy(&bytes).into_owned());
    if body.as_deref().is_some_and(drm_registry_staged_in_user_reg) {
        return Ok(false);
    }
    if ctx.cancel.is_cancelled() {
        return Err(aborted());
    }
    if let Some(body) = &body {
        log::info!(
            "stageDrmBottle: appId {} registry not staged: {}",
            input.app_id,
            drm_registry_mismatches(body).join(", ")
        );
    }
    let commands = build_drm_registry_commands();
    let mut sink = input.stage_log_dir.as_deref().and_then(|dir| {
        open_stage_wine_log(dir, &input.app_id, (ctx.clock)(), &target.bottle_name)
    });
    if sink.is_some() {
        log::info!(
            "stageDrmBottle: appId {} stage wine log opened",
            input.app_id
        );
    }
    let stamp = || iso_from_ms((ctx.clock)());
    sink_write(
        &mut sink,
        &format!("[gamelib] stage attempt 0 {}\n", stamp()),
    );
    let mut err = run_reg_argv(ctx, target, &commands, &mut sink).await;
    // A fresh bottle's first wine session can wedge (winedevice HID spin): end it and retry once on a fresh session.
    // `reg add /f` is idempotent.
    for attempt in 0..DRM_REG_ADD_RETRIES {
        let Some(why) = err.as_deref().filter(|e| e.contains("timed out after")) else {
            break;
        };
        if ctx.cancel.is_cancelled() {
            return Err(aborted());
        }
        log::warn!(
            "stageDrmBottle: appId {} {why}; ending the stage session and retrying",
            input.app_id
        );
        log_timeout_listing(ctx, input, target, &mut sink).await;
        ctx.procs.end_stage_session(target.clone()).await;
        sink_write(
            &mut sink,
            &format!("[gamelib] stage attempt {} {}\n", attempt + 1, stamp()),
        );
        err = run_reg_argv(ctx, target, &commands, &mut sink).await;
        if err.is_none() {
            log::info!(
                "stageDrmBottle: appId {} stage retry passed on attempt {}",
                input.app_id,
                attempt + 1
            );
        }
    }
    if let Some(err) = err {
        log::warn!("stageDrmBottle: appId {} {err}", input.app_id);
        if err.contains("timed out after") {
            log_timeout_listing(ctx, input, target, &mut sink).await;
        }
        return Err(fail(&err));
    }
    log::info!(
        "stageDrmBottle: appId {} registered {DRM_STEAMCLIENT64_WIN} under HKCU ActiveProcess",
        input.app_id
    );
    Ok(true)
}

/// Lists the bottle's processes for the log and the stage log. Runs on every timed-out attempt, BEFORE the session is ended.
async fn log_timeout_listing(
    ctx: &StageCtx<'_>,
    input: &StageInput,
    target: &BottleTarget,
    sink: &mut Option<StageWineLog>,
) {
    let procs = ctx
        .procs
        .list_bottle_processes(target.bottle_dir.clone())
        .await;
    let listed: Vec<&str> = procs.iter().take(20).map(String::as_str).collect();
    let line = format!(
        "stageDrmBottle: appId {} bottle processes at timeout: {}",
        input.app_id,
        listed.join(",")
    );
    log::warn!("{line}");
    sink_write(sink, &format!("[gamelib] {line}\n"));
}

/// `runRegArgv`: the `reg add` lists in order, each bounded; the first failure ends the run with its cause, `None` when all
/// four were written. What the wine session printed, stderr included, goes to the stage log once each command has ended
/// and never into a cause: wine prints bottle and prefix paths there, and the cause is logged at warn here and in
/// `setup::fail` and emitted as the `[bridge-notice]` cause token (T-28-04, WR-04). A failed command's cause is its name
/// and exit code only.
async fn run_reg_argv(
    ctx: &StageCtx<'_>,
    target: &BottleTarget,
    commands: &[Vec<String>; 4],
    sink: &mut Option<StageWineLog>,
) -> Option<String> {
    for argv in commands {
        let value_name = argv.get(4).map(String::as_str).unwrap_or_default();
        match ctx
            .wine
            .reg_add(target.clone(), argv.clone(), ctx.reg_timeout_ms)
            .await
        {
            RegAddOutcome::TimedOut => {
                return Some(format!(
                    "reg add {value_name} timed out after {} ms",
                    ctx.reg_timeout_ms
                ));
            }
            RegAddOutcome::Done { code, output, .. } => {
                // The session's whole output, stderr included, goes to the private stage wine log and nowhere else.
                sink_write(sink, &output);
                if code != Some(0) {
                    let code = code.map_or_else(|| "null".to_string(), |c| c.to_string());
                    return Some(format!("reg add {value_name} failed code={code}"));
                }
            }
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;
    use std::time::Duration;

    use gamelib_core::process::BoxFuture;
    use gamelib_steaminstall::bridge_ops::SelectFilesArgs;

    use super::*;

    /// A wine port that answers `0` to every `reg add`, counts the calls and notes which registrants the shutdown registry
    /// held while the first one ran.
    struct Probe<'a> {
        calls: Mutex<usize>,
        held: Mutex<Option<Vec<&'static str>>>,
        shutdown: &'a Shutdown,
    }

    impl WineRegPort for Probe<'_> {
        fn reg_add(&self, _: BottleTarget, _: Vec<String>, _: u64) -> BoxFuture<RegAddOutcome> {
            *self.calls.lock().unwrap() += 1;
            let mut held = self.held.lock().unwrap();
            if held.is_none() {
                *held = Some(self.shutdown.drain(Duration::ZERO));
            }
            Box::pin(async {
                RegAddOutcome::Done {
                    code: Some(0),
                    stderr: String::new(),
                    output: String::new(),
                }
            })
        }
    }

    /// Puts a fixture file in place. The stage itself writes a bottle file only through the atomic helper; this is the
    /// test's own.
    fn put(path: impl AsRef<Path>, body: impl AsRef<[u8]>) -> std::io::Result<()> {
        use std::io::Write;
        fs::OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(true)
            .open(path)?
            .write_all(body.as_ref())
    }

    struct NoProcs;

    impl BottleProcPort for NoProcs {
        fn list_bottle_processes(&self, _: PathBuf) -> BoxFuture<Vec<String>> {
            Box::pin(async { Vec::new() })
        }
        fn end_stage_session(&self, _: BottleTarget) -> BoxFuture<()> {
            Box::pin(async {})
        }
    }

    struct NoDepot;

    impl DepotSelectPort for NoDepot {
        fn select_files(&self, _: SelectFilesArgs, _: CancellationToken) -> BoxFuture<Value> {
            Box::pin(async { json!({ "status": "error", "files": [] }) })
        }
    }

    /// A game in `GameLibSteamBridge-<app>` with a ready Valve client and component.
    fn input(root: &Path, app: &str, bottle_name: &str, bottle_dir: PathBuf) -> StageInput {
        let install = bottle_dir.join("drive_c/Program Files (x86)/Steam/steamapps/common/Game");
        fs::create_dir_all(&install).unwrap();
        put(install.join("Game.exe"), "MZ-exe").unwrap();
        let valve = root.join("valve");
        let comp = root.join("comp");
        for (dir, names) in [
            (&valve, DRM_VALVE_FILES.as_slice()),
            (&comp, DRM_COMPONENT_FILES.as_slice()),
        ] {
            fs::create_dir_all(dir).unwrap();
            for name in names {
                put(dir.join(name), format!("MZ-{name}")).unwrap();
            }
        }
        StageInput {
            app_id: app.to_string(),
            bottle_name: bottle_name.to_string(),
            bottle_dir,
            settings: Value::Null,
            runner_bin_dir: None,
            exe_path: install.join("Game.exe"),
            install_root: install,
            installdir: "Game".to_string(),
            valve_client_dir: valve,
            component_dir: comp,
            extra_exe_dirs: Vec::new(),
            default_steam_path: None,
            stage_log_dir: None,
        }
    }

    fn run(
        shutdown: &Shutdown,
        wine: &Probe<'_>,
        input: &StageInput,
    ) -> Result<StageOk, DrmStepError> {
        let cancel = CancellationToken::new();
        let clock = || 0u64;
        let ctx = StageCtx::new(wine, &NoProcs, &NoDepot, &cancel, shutdown, &clock);
        tokio::runtime::Builder::new_current_thread()
            .build()
            .unwrap()
            .block_on(stage_drm_bottle(&ctx, input))
    }

    fn probe(shutdown: &Shutdown) -> Probe<'_> {
        Probe {
            calls: Mutex::new(0),
            held: Mutex::new(None),
            shutdown,
        }
    }

    /// Every path under `root`, sorted: what a refused stage must leave exactly as it found it.
    fn listing(root: &Path) -> Vec<PathBuf> {
        let mut out = Vec::new();
        let mut stack = vec![root.to_path_buf()];
        while let Some(dir) = stack.pop() {
            for entry in fs::read_dir(&dir).unwrap().flatten() {
                out.push(entry.path());
                if entry.file_type().unwrap().is_dir() {
                    stack.push(entry.path());
                }
            }
        }
        out.sort();
        out
    }

    #[test]
    fn another_apps_bottle_is_refused_before_any_write_or_wine_call() {
        let dir = tempfile::tempdir().unwrap();
        let root = fs::canonicalize(dir.path()).unwrap();
        // The input names app 1, and a bottle that is app 2's, in its own folder.
        let other = root.join("Bottles/GameLibSteamBridge-2");
        let stage_input = input(&root, "1", "GameLibSteamBridge-2", other);
        let before = listing(&root);
        let shutdown = Shutdown::new();
        let wine = probe(&shutdown);
        let answer = run(&shutdown, &wine, &stage_input).expect_err("refused");
        assert_eq!(answer.step, DrmStep::BottleStage);
        assert!(
            answer.cause.contains("own bridge bottle"),
            "{}",
            answer.cause
        );
        assert_eq!(*wine.calls.lock().unwrap(), 0);
        assert_eq!(listing(&root), before);
    }

    #[test]
    fn a_bottle_directory_that_is_not_the_bottles_own_folder_is_refused() {
        let dir = tempfile::tempdir().unwrap();
        let root = fs::canonicalize(dir.path()).unwrap();
        // The right name, in a folder that is not that bottle's.
        let wrong = root.join("Bottles/GameLibSteamBridge-2");
        let stage_input = input(&root, "1", "GameLibSteamBridge-1", wrong);
        let before = listing(&root);
        let shutdown = Shutdown::new();
        let wine = probe(&shutdown);
        let answer = run(&shutdown, &wine, &stage_input).expect_err("refused");
        assert!(
            answer.cause.contains("own bridge bottle"),
            "{}",
            answer.cause
        );
        assert_eq!(listing(&root), before);
    }

    #[test]
    fn a_bottle_name_that_is_not_a_bottle_name_is_refused_as_such() {
        let dir = tempfile::tempdir().unwrap();
        let root = fs::canonicalize(dir.path()).unwrap();
        for bad in ["../x", "a/b", " ", ""] {
            let stage_input = input(&root, "1", bad, root.join("Bottles/x"));
            let shutdown = Shutdown::new();
            let wine = probe(&shutdown);
            let answer = run(&shutdown, &wine, &stage_input).expect_err("refused");
            assert_eq!(answer.cause, "invalid bottle name", "{bad:?}");
        }
    }

    #[test]
    fn the_stage_holds_a_steambridge_drm_registrant_for_its_duration_only() {
        let dir = tempfile::tempdir().unwrap();
        let root = fs::canonicalize(dir.path()).unwrap();
        let bottle = root.join("Bottles/GameLibSteamBridge-1");
        let stage_input = input(&root, "1", "GameLibSteamBridge-1", bottle);
        let shutdown = Shutdown::new();
        let wine = probe(&shutdown);
        let ok = run(&shutdown, &wine, &stage_input).expect("a fresh bottle stages");
        assert!(ok.registry_written);
        assert_eq!(*wine.calls.lock().unwrap(), 4);
        // Held while the first reg add ran...
        assert_eq!(
            wine.held.lock().unwrap().clone(),
            Some(vec![STAGE_REGISTRANT])
        );
        // ...and released at the answer.
        assert!(shutdown.drain(Duration::ZERO).is_empty());
    }

    /// A wine port whose every `reg add` fails with code 1, a stderr (longer than the 120 characters the cause used to
    /// carry) and an output both holding a home-path-shaped text.
    struct FailingWine {
        text: String,
    }

    impl WineRegPort for FailingWine {
        fn reg_add(&self, _: BottleTarget, _: Vec<String>, _: u64) -> BoxFuture<RegAddOutcome> {
            let text = self.text.clone();
            Box::pin(async move {
                RegAddOutcome::Done {
                    code: Some(1),
                    stderr: text.clone(),
                    output: text,
                }
            })
        }
    }

    #[test]
    fn a_failed_reg_add_answers_its_code_and_none_of_wines_stderr() {
        let dir = tempfile::tempdir().unwrap();
        let root = fs::canonicalize(dir.path()).unwrap();
        let bottle = root.join("Bottles/GameLibSteamBridge-1");
        let mut stage_input = input(&root, "1", "GameLibSteamBridge-1", bottle);
        let logs = root.join("stage-logs");
        stage_input.stage_log_dir = Some(logs.clone());
        let shutdown = Shutdown::new();
        let text = format!(
            "wine: created the configuration directory '/Users/someone/Library/Bottles/GameLibSteamBridge-1' {}",
            "x".repeat(200)
        );
        let wine = FailingWine { text: text.clone() };
        let cancel = CancellationToken::new();
        let clock = || 0u64;
        let ctx = StageCtx::new(&wine, &NoProcs, &NoDepot, &cancel, &shutdown, &clock);
        let answer = tokio::runtime::Builder::new_current_thread()
            .build()
            .unwrap()
            .block_on(stage_drm_bottle(&ctx, &stage_input))
            .expect_err("the reg add failed");
        assert_eq!(answer.step, DrmStep::BottleStage);
        assert_eq!(answer.cause, "reg add SteamClientDll64 failed code=1");
        // The text is in the private stage wine log, and only there.
        let written: Vec<String> = fs::read_dir(&logs)
            .unwrap()
            .flatten()
            .map(|e| fs::read_to_string(e.path()).unwrap())
            .collect();
        assert_eq!(written.len(), 1, "one stage wine log");
        assert!(written[0].contains(&text), "the log holds wine's output");
    }

    #[test]
    fn once_shutdown_has_started_no_stage_begins() {
        let dir = tempfile::tempdir().unwrap();
        let root = fs::canonicalize(dir.path()).unwrap();
        let bottle = root.join("Bottles/GameLibSteamBridge-1");
        let stage_input = input(&root, "1", "GameLibSteamBridge-1", bottle);
        let before = listing(&root);
        let shutdown = Shutdown::new();
        shutdown.drain(Duration::ZERO);
        let wine = probe(&shutdown);
        let answer = run(&shutdown, &wine, &stage_input).expect_err("aborted");
        assert_eq!(answer.cause, "aborted");
        assert_eq!(*wine.calls.lock().unwrap(), 0);
        assert_eq!(listing(&root), before);
    }

    #[test]
    fn the_production_bound_of_a_reg_add_is_fifteen_seconds() {
        let shutdown = Shutdown::new();
        let wine = probe(&shutdown);
        let cancel = CancellationToken::new();
        let clock = || 0u64;
        let ctx = StageCtx::new(&wine, &NoProcs, &NoDepot, &cancel, &shutdown, &clock);
        assert_eq!(ctx.reg_timeout_ms, 15_000);
    }

    #[test]
    fn the_staged_source_check_wants_a_regular_mz_file() {
        let dir = tempfile::tempdir().unwrap();
        let good = dir.path().join("good.dll");
        put(&good, "MZ-x").unwrap();
        assert!(source_ok(&good));
        for (name, body) in [("elf", "ELF-x"), ("empty", ""), ("one", "M")] {
            let path = dir.path().join(name);
            put(&path, body).unwrap();
            assert!(!source_ok(&path), "{name}");
        }
        assert!(!source_ok(&dir.path().join("missing")));
        assert!(!source_ok(dir.path()));
    }

    #[test]
    fn two_files_are_the_same_only_when_both_were_read_and_match() {
        let dir = tempfile::tempdir().unwrap();
        let [one, twin, other] = ["one.dll", "twin.dll", "other.dll"].map(|n| dir.path().join(n));
        put(&one, "MZ-x").unwrap();
        put(&twin, "MZ-x").unwrap();
        put(&other, "MZ-y").unwrap();
        let [gone, lost] = ["gone.dll", "lost.dll"].map(|n| dir.path().join(n));
        for (a, b, same, row) in [
            (&gone, &lost, false, "two missing"),
            (&gone, &one, false, "the first missing"),
            (&one, &gone, false, "the second missing"),
            (&one, &twin, true, "two equal"),
            (&one, &other, false, "two different"),
        ] {
            assert_eq!(same_content(a, b), same, "{row}");
        }
    }
}
