//! The Steam install path in the shell (Phase 90.1, plan 19, SC2, D-19): the production ports under
//! `gamelib-steaminstall`, the `steaminstall_*` rustInvoke channels and the sidecar-EOF and exit hooks.
//!
//! [`install_steaminstall`] builds the one [`InstallCtx`] at boot over the production ports and installs
//! it (`gamelib_steaminstall::ctx`). Boot does no I/O: the manifest cache directory, the prompt-ack store,
//! the bundled helper check and the catalog all happen on first use. A channel before the boot answers
//! `steaminstall:not-ready`, never a TS path.
//!
//! Each handler runs on the rustInvoke worker thread (a plain thread, never a tokio one), so a crate op
//! may block for the length of a depot job; the crate reaches the CM only through
//! `asyncapi::call_blocking`. A handler decodes the generated Args first, then the crate decodes again,
//! strictly (`gamelib_steaminstall::ops`).
//!
//! T-28-04: no handler logs an argument, a path, a key, a request code or a URL. A handler logs its channel
//! and its outcome word only. No channel carries a helper path (T-90.1-54): the shell names the bundled
//! `steam-bridge-helper` itself, and the helper port spawns nothing else but the crate's fixed probes.

use super::*;
use gamelib_core::clock::SystemClock;
use gamelib_core::process::{ProcSpec, SpecOutput, SpecRunner};
use gamelib_core::shutdown::global;
use gamelib_i18n::Catalog;
use gamelib_steamcm::asyncapi;
use gamelib_steaminstall::plan::CancelToken;
use gamelib_steaminstall::ports::{
    ExplainedOutput, Frontend, HelperFailure, HelperOutput, HelperRun, InstallCtx, InstallPaths,
    JobRunner, Opener, PromptAcks,
};
use gamelib_steaminstall::prod::{
    DepotJobRunner, RealSleeper, SafetyWire, ServicesInstallCm, SteamlibOwner, SteampollOps,
};
use gamelib_steaminstall::update::UpdateSettings;
use gamelib_steampoll::profile::SidecarProfile;
use gamelib_store::host::Store;
use gamelib_store::json::Json;
use gamelib_store::table::row_for_key;
use std::path::{Path, PathBuf};
use std::sync::RwLock;

/// The shell-only, ack-less frame a progress advance reaches the sidecar's bus on (the TS stall watchdog,
/// `appRuntime.events`): `{ event, payload }`, labels and counts only. The sidecar listener is 90.1-20's.
/// Only a progress advance is framed (`sidecar_progress_frame`, G-95.2-5).
pub(crate) const PROGRESS_FRAME: &str = "steamInstallProgress";

/// The Steam account document, which holds the Steam bottle's name.
const STEAM_CONFIG_ROW: &str = "steam_store/config";
/// The "don't ask again for this build" acknowledgements (`updatePromptAck.ts`).
const PROMPT_ACK_ROW: &str = "store_cache/steam_update_prompt_ack";
// The Steam bottle when none is stored (`DEFAULT_STEAM_BOTTLE_NAME`): the engine's one definition of the shared bottle's
// name (96.3-06).
use gamelib_engine::bottles::paths::STEAM_BOTTLE_DEFAULT_NAME as DEFAULT_STEAM_BOTTLE;

/// The `platform` an op branches on: the TS `process.platform`.
const fn host_platform() -> &'static str {
    if cfg!(target_os = "macos") {
        "darwin"
    } else if cfg!(target_os = "windows") {
        "win32"
    } else {
        "linux"
    }
}

// ---------------------------------------------------------------------------------------------
// The production ports
// ---------------------------------------------------------------------------------------------

/// A frontend payload as the emitter's argument list: an array is the rest arguments, anything else one.
fn frontend_args(payload: Value) -> Vec<Value> {
    match payload {
        Value::Array(items) => items,
        other => vec![other],
    }
}

/// The `steamInstallProgress` frame's one argument.
fn progress_frame_payload(event: &str, payload: Value) -> Value {
    serde_json::json!({ "event": event, "payload": payload })
}

/// The `steamInstallProgress` frame for one bus event, or `None` when the sidecar can use none (G-95.2-5). The
/// sidecar's one listener of this frame feeds the stall watchdog, which reads only a progress advance: an event
/// starting `progressUpdate-` whose payload status is `installing` or `repairing`. `gameStatusUpdate` has no bus
/// listener in the sidecar (90.1-RESEARCH A4; `LaunchFrontend::bus` drops it for the same reason), and the
/// cancel-delete's settling `done` frame reaches the renderer through `emit`. The full shape stays the sidecar
/// schema's to check; this filter only stops frames that can never pass it.
fn sidecar_progress_frame(event: &str, payload: Value) -> Option<Value> {
    let advance = event.starts_with("progressUpdate-")
        && matches!(
            payload.get("status").and_then(Value::as_str),
            Some("installing" | "repairing")
        );
    advance.then(|| progress_frame_payload(event, payload))
}

/// Hands one event of the Steam install bus, native or bridge, to the download queue's install observer
/// (93-08, D-17): every `progressUpdate-<app>` and `installAwaitingUser-<app>`, whether or not a sidecar frame
/// follows. Any other event is not the observer's.
fn tap_install_observer(event: &str, payload: &Value) {
    use gamelib_engine::install_observer;
    if let Some(app_name) = event.strip_prefix("progressUpdate-") {
        install_observer::progress(app_name, payload);
    } else if let Some(app_name) = event.strip_prefix("installAwaitingUser-") {
        if let Some(awaiting) = payload.as_bool() {
            install_observer::awaiting_user(app_name, awaiting);
        }
    }
}

/// What the renderer and the sidecar's bus see. A frame sent while no sidecar exists is dropped: it costs
/// one stall-watchdog tick, never a state.
pub(crate) struct ShellFrontend {
    emitter: TauriFrontendEmitter,
}

impl ShellFrontend {
    /// The one production frontend, for any context that reports progress the way the install path does
    /// (the redist runner, 95.1-03). Builds a handle; sends nothing.
    pub(crate) fn new(app: &AppHandle) -> ShellFrontend {
        ShellFrontend {
            emitter: TauriFrontendEmitter(app.clone()),
        }
    }
}

impl Frontend for ShellFrontend {
    fn emit(&self, channel: &str, payload: Value) {
        gamelib_core::emitter::FrontendEmitter::emit(
            &self.emitter,
            channel,
            frontend_args(payload),
        );
    }

    /// Taps the install observer, then frames only a progress advance to the sidecar; every other bus event is
    /// dropped, with no log line (it fires on every status change).
    fn bus(&self, event: &str, payload: Value) {
        tap_install_observer(event, &payload);
        if let Some(frame) = sidecar_progress_frame(event, payload) {
            engine_dispatch::send_frame_to_sidecar(PROGRESS_FRAME, vec![frame]);
        }
    }
}

/// Opens a `steam://` URL through the vetted opener (`open_external`'s scheme allowlist). The opener's own
/// error text is not carried: it can name the URL.
pub(crate) struct ShellOpener {
    app: AppHandle,
}

impl ShellOpener {
    /// The vetted opener over `app` (96-13: the helper context's opener off macOS). Builds a handle; opens nothing.
    pub(crate) fn new(app: &AppHandle) -> ShellOpener {
        ShellOpener { app: app.clone() }
    }
}

impl Opener for ShellOpener {
    fn open(&self, url: &str) -> Result<(), String> {
        open_external(url.to_string(), self.app.clone())
            .map_err(|_| "steaminstall:open-failed".to_string())
    }
}

/// Everything a helper run's stdout may hold before the run counts as truncated (the HelperRun contract,
/// `ports.rs`).
const HELPER_STDOUT_CAP: usize = 64 * 1024;

/// What the uninstall's process-table read (`ps -A -ww -o args=`) may print before it counts as truncated.
/// A busy Mac printed 197 KB on 2026-12-05, three times [`HELPER_STDOUT_CAP`], so the 64 KiB bound
/// refused every uninstall; 8 MiB is about 40 times that measurement, and it is held for one check at a
/// time. The bundled helper and the other fixed probes keep the small bound.
const PROCESS_TABLE_STDOUT_CAP: usize = 8 * 1024 * 1024;

/// The fixed probes the crate runs through the helper port, exactly as the crate builds them: the Steam
/// process probes (`update.rs`) and the Windows free-space read (`update_info.rs`). `df -P -k <dir>` is
/// the one probe with an argument, checked on its own.
const FIXED_PROBES: &[&[&str]] = &[
    &["/usr/bin/pgrep", "-x", "steam_osx"],
    &["pgrep", "-x", "steam"],
    &[
        r"C:\Windows\System32\tasklist.exe",
        "/FI",
        "IMAGENAME eq steam.exe",
        "/FO",
        "CSV",
        "/NH",
    ],
    &[
        "powershell",
        "Get-CimInstance",
        "-Class",
        "Win32_LogicalDisk",
        "-Property",
        "Caption,FreeSpace,Size",
        "|",
        "Select-Object",
        "Caption,FreeSpace,Size",
        "|",
        "ConvertTo-Json",
        "-Compress",
    ],
];

/// The process-table read the uninstall's running check makes (`delete.rs`), the one argv admitted beside
/// the helper by 90.1-13 (T-90.1-54).
const PROCESS_TABLE: [&str; 5] = ["/bin/ps", "-A", "-ww", "-o", "args="];

/// What one run is allowed to be.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Spawn {
    /// The bundled `steam-bridge-helper`, with the arguments the crate builds.
    Helper,
    /// `/bin/ps -A -ww -o args=`, run with an empty environment: it reads the process table only, so it
    /// inherits no profile at all.
    ProcessTable,
    /// One of the fixed Steam-process or free-space probes.
    Probe,
}

impl Spawn {
    fn label(self) -> &'static str {
        match self {
            Spawn::Helper => "steam-install-helper",
            Spawn::ProcessTable | Spawn::Probe => "steam-install-probe",
        }
    }
}

/// T-90.1-54: the argv a run may have. The helper only at the shell's own guarded bundled path; else
/// exactly one of the fixed probes; `None` for anything else (nothing is spawned then).
fn vet_spawn(argv: &[String], helper: Option<&Path>) -> Option<Spawn> {
    let (program, _) = argv.split_first()?;
    if helper.is_some_and(|h| Path::new(program) == h) {
        return Some(Spawn::Helper);
    }
    let words: Vec<&str> = argv.iter().map(String::as_str).collect();
    if words == PROCESS_TABLE {
        return Some(Spawn::ProcessTable);
    }
    if FIXED_PROBES.contains(&words.as_slice()) {
        return Some(Spawn::Probe);
    }
    match words.as_slice() {
        ["df", "-P", "-k", dir] if Path::new(dir).is_absolute() => Some(Spawn::Probe),
        _ => None,
    }
}

/// The bundled helper when it is the shell's own: absolute, not climbing, named `steam-bridge-helper`
/// and resolving to an existing file (T-79-104, the steamsvc check).
fn guarded_bundled_helper(bundled: Option<&Path>) -> Option<PathBuf> {
    let p = lexically_guarded_bundled_helper(bundled)?;
    std::fs::canonicalize(&p).ok().map(|_| p)
}

/// [`guarded_bundled_helper`] without the file lookup: absolute, not climbing and named `steam-bridge-helper`.
/// The helper context (96-13) is built at boot with no I/O, so it takes only this half; a bundled file that is
/// not there answers at the first spawn, not at boot.
pub(crate) fn lexically_guarded_bundled_helper(bundled: Option<&Path>) -> Option<PathBuf> {
    let p = bundled?;
    let climbs = p
        .components()
        .any(|c| matches!(c, std::path::Component::ParentDir));
    if !p.is_absolute()
        || climbs
        || p.file_name().and_then(|n| n.to_str()) != Some("steam-bridge-helper")
    {
        return None;
    }
    Some(p.to_path_buf())
}

/// The HelperRun contract on a finished spec run: `code` is `None` for a timeout, a cancel, a kill or a
/// stdout over the cap, and a spawn that failed answers empty output. `failure` says which of those it
/// was (`None` when the run ended with its code).
fn explain(out: SpecOutput) -> ExplainedOutput {
    let spawn_failed =
        out.code.is_none() && out.signal.is_none() && !out.timed_out && !out.cancelled;
    if spawn_failed {
        return ExplainedOutput {
            output: HelperOutput::default(),
            failure: Some(HelperFailure::SpawnFailed),
        };
    }
    let failure = if out.timed_out {
        Some(HelperFailure::TimedOut)
    } else if out.cancelled {
        Some(HelperFailure::Cancelled)
    } else if out.signal.is_some() {
        Some(HelperFailure::Killed)
    } else if out.truncated {
        Some(HelperFailure::Truncated {
            kept_bytes: out.stdout.len(),
        })
    } else {
        None
    };
    ExplainedOutput {
        output: HelperOutput {
            stdout: out.stdout,
            stderr: out.stderr,
            code: if failure.is_none() { out.code } else { None },
        },
        failure,
    }
}

/// The HelperRun answer alone: what `run` has always returned.
#[cfg(test)]
fn helper_output(out: SpecOutput) -> HelperOutput {
    explain(out).output
}

/// Logs why a run failed: the spawn kind's label and a fixed cause, never the argv, the stdout or the
/// stderr (T-90.2-75: the process table carries other programs' arguments).
fn log_run_failed(label: &str, failure: &HelperFailure) {
    shell_eprintln!(
        "[shell] steaminstall: {label} run failed: {}",
        failure.describe()
    );
}

/// The spec one vetted run spawns with: the stdout bound of its kind (the process table has its own),
/// no console on Windows, and for the process table an empty environment (T-90.1-54).
fn probe_spec(kind: Spawn, program: String, args: Vec<String>, timeout: Duration) -> ProcSpec {
    let mut spec = ProcSpec::new(kind.label(), program);
    spec.argv = args;
    spec.timeout = Some(timeout);
    spec.max_buffer = match kind {
        Spawn::ProcessTable => PROCESS_TABLE_STDOUT_CAP,
        Spawn::Helper | Spawn::Probe => HELPER_STDOUT_CAP,
    };
    spec.hide_window = true;
    if kind == Spawn::ProcessTable {
        spec.replace_env = true;
        spec.env = Vec::new();
    }
    spec
}

/// Runs the bundled helper and the crate's fixed probes through `gamelib-proc` (`SpawnClass::Helper`,
/// reaped with GameLib, no console on Windows). Never a bare `Command`.
pub(crate) struct ShellHelperRun {
    bundled: Option<PathBuf>,
}

impl ShellHelperRun {
    /// The runner over the bundled helper path (`None` off macOS). Builds a handle; runs nothing.
    pub(crate) fn new(bundled: Option<PathBuf>) -> ShellHelperRun {
        ShellHelperRun { bundled }
    }

    fn run_with(
        &self,
        argv: Vec<String>,
        timeout: Duration,
        cancel: Option<&CancelToken>,
    ) -> ExplainedOutput {
        let helper = self.helper_path();
        let Some(kind) = vet_spawn(&argv, helper.as_deref()) else {
            let failure = HelperFailure::Refused;
            log_run_failed("unvetted", &failure);
            return ExplainedOutput {
                output: HelperOutput::default(),
                failure: Some(failure),
            };
        };
        let mut parts = argv.into_iter();
        let program = parts.next().unwrap_or_default();
        let mut spec = probe_spec(kind, program, parts.collect(), timeout);
        let stop = gamelib_launch::CancellationToken::new();
        spec.cancel = Some(stop.clone());
        // `--wait` runs end when the op is cancelled (the TS AbortSignal), as well as on the shutdown.
        let _listener = cancel.map(|token| {
            let stop = stop.clone();
            token.on_cancel(move || stop.cancel())
        });
        if cancel.is_some_and(CancelToken::is_cancelled) {
            stop.cancel();
        }
        let explained = match asyncapi::call_blocking(async move {
            gamelib_proc::spec::SpecProcRunner.run(spec, None).await
        }) {
            Ok(out) => explain(out),
            Err(_) => ExplainedOutput {
                output: HelperOutput::default(),
                failure: Some(HelperFailure::BlockingCallFailed),
            },
        };
        if let Some(failure) = &explained.failure {
            log_run_failed(kind.label(), failure);
        }
        explained
    }
}

impl HelperRun for ShellHelperRun {
    fn run(&self, argv: Vec<String>, timeout: Duration) -> HelperOutput {
        self.run_with(argv, timeout, None).output
    }

    fn run_explained(&self, argv: Vec<String>, timeout: Duration) -> ExplainedOutput {
        self.run_with(argv, timeout, None)
    }

    fn helper_path(&self) -> Option<PathBuf> {
        guarded_bundled_helper(self.bundled.as_deref())
    }

    fn run_cancellable(
        &self,
        argv: Vec<String>,
        timeout: Duration,
        cancel: &CancelToken,
    ) -> HelperOutput {
        self.run_with(argv, timeout, Some(cancel)).output
    }
}

/// One store document over the shell's store host, opened on first use (a store already open is shared).
fn open_store(user_data: &Path, key: &str) -> Option<Arc<Store>> {
    let row = row_for_key(key)?;
    let name = row.name.as_deref()?;
    let path = user_data.join(&row.dir).join(format!("{name}.json"));
    store_boot::host().open_row(row, path).ok()
}

/// `updatePromptAck.ts` `NUMERIC`.
fn is_ack_number(s: &str) -> bool {
    !s.is_empty() && s.len() <= 20 && s.bytes().all(|b| b.is_ascii_digit())
}

/// The `steam_update_prompt_ack` document: appId -> the build the prompt was acknowledged at. A change
/// applies with origin Rust, so the sidecar's mirror hears it. A failed write only means the prompt shows
/// again.
pub(crate) struct ShellPromptAcks {
    user_data: PathBuf,
}

impl PromptAcks for ShellPromptAcks {
    fn get(&self, app_id: &str) -> Option<String> {
        let store = open_store(&self.user_data, PROMPT_ACK_ROW)?;
        store
            .get(app_id)
            .and_then(|v| v.as_str().map(str::to_string))
            .filter(|build| is_ack_number(build))
    }

    fn set(&self, app_id: &str, target_build: &str) -> Result<(), String> {
        if !is_ack_number(app_id) || !is_ack_number(target_build) {
            return Err("steaminstall:ack-not-numeric".to_string());
        }
        let store = open_store(&self.user_data, PROMPT_ACK_ROW)
            .ok_or_else(|| "steaminstall:ack-store".to_string())?;
        store
            .set(app_id, Json::from(Value::String(target_build.to_string())))
            .map_err(|e| format!("steaminstall:ack-set:{}", e.kind()))
    }
}

/// Creates `dir` owner-only (0700 on unix), as `depot_dispatch`'s manifest cache.
fn ensure_private_dir(dir: &Path) -> Result<(), String> {
    let mut builder = std::fs::DirBuilder::new();
    builder.recursive(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        builder.mode(0o700);
    }
    builder
        .create(dir)
        .map_err(|_| "depot:cache-dir".to_string())
}

/// The depot runner over the shell-owned manifest cache, which it creates on the first job (boot does no
/// I/O).
pub(crate) struct ShellJobRunner {
    inner: DepotJobRunner,
}

impl JobRunner for ShellJobRunner {
    fn run(
        &self,
        op: &str,
        request: &Value,
        host: Arc<dyn gamelib_depot::JobHost>,
    ) -> Result<Value, String> {
        ensure_private_dir(&self.inner.cache_dir)?;
        self.inner.run(op, request, host)
    }

    fn cancel(&self, job_id: &str) -> bool {
        self.inner.cancel(job_id)
    }
}

// ---------------------------------------------------------------------------------------------
// The settings and the catalog each op reads
// ---------------------------------------------------------------------------------------------

/// What the shell reads fresh for each op: the settings facts and the catalog in the profile's language.
pub(crate) struct OpEnv {
    settings: Box<dyn Fn() -> UpdateSettings + Send + Sync>,
    catalog: Box<dyn Fn() -> Arc<Catalog> + Send + Sync>,
}

static OP_ENV: RwLock<Option<Arc<OpEnv>>> = RwLock::new(None);

fn op_env() -> Option<Arc<OpEnv>> {
    OP_ENV.read().unwrap_or_else(|e| e.into_inner()).clone()
}

fn set_op_env(env: Option<Arc<OpEnv>>) {
    *OP_ENV.write().unwrap_or_else(|e| e.into_inner()) = env;
}

/// The settings facts the install ops read, read now (90.2-20: the Steam launch path reads the same
/// `defaultSteamPath` and Steam bottle). `None` before [`install_steaminstall`].
pub(crate) fn op_settings() -> Option<UpdateSettings> {
    op_env().map(|env| (env.settings)())
}

/// The catalog in the profile's language now, as the install ops read it (90.2-20 shares it with the
/// Steam launch path). `None` before [`install_steaminstall`].
pub(crate) fn op_catalog() -> Option<Arc<Catalog>> {
    op_env().map(|env| (env.catalog)())
}

/// One Steam store document over the shell's store host (90.2-20: the Steam launch path's
/// `steam_store/config` and `store_cache/steam_metadata`), opened on first use.
pub(crate) fn open_steam_store(user_data: &Path, key: &str) -> Option<Arc<Store>> {
    open_store(user_data, key)
}

/// `defaultSteamPath` (the discovered Steam root when none is stored), without its `'` characters, as
/// `nativeSteamRoot` read it; and the Steam bottle's name (`wineCrossoverBottle`, else the default).
fn production_settings(profile: &SidecarProfile, user_data: &Path) -> UpdateSettings {
    let default_steam_path = profile
        .default_steam_path()
        .unwrap_or_else(|| gamelib_steamfiles::discover::discover_default().path)
        .replace('\'', "");
    let stored = open_store(user_data, STEAM_CONFIG_ROW)
        .and_then(|store| store.get("wineCrossoverBottle"))
        .and_then(|v| v.as_str().map(str::to_string));
    UpdateSettings {
        default_steam_path,
        steam_bottle: Some(steam_bottle_setting(stored.as_deref())),
    }
}

/// The Steam bottle name the ops build paths from: the stored `wineCrossoverBottle` only when
/// `sanitize_bottle_name` leaves it unchanged, else the default (IN-04). The name feeds cancel-delete's
/// allow-list, the poll roots and the target-override check, so a blank, padded or traversal name
/// (`../x`, `a/b`, `..`) never reaches a path.
fn steam_bottle_setting(stored: Option<&str>) -> String {
    stored
        .filter(|name| {
            gamelib_steaminstall::bridge_facts::sanitize_bottle_name(name) == Some(*name)
        })
        .unwrap_or(DEFAULT_STEAM_BOTTLE)
        .to_string()
}

/// The catalog for the profile's language now, reloaded only when the language changed.
fn production_catalog(profile: &SidecarProfile, locales_dir: &Path) -> Arc<Catalog> {
    static CACHE: Mutex<Option<(String, Arc<Catalog>)>> = Mutex::new(None);
    let language = profile.language().unwrap_or_else(|| "en".to_string());
    let mut cache = CACHE.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((cached, catalog)) = cache.as_ref() {
        if *cached == language {
            return Arc::clone(catalog);
        }
    }
    let catalog = Arc::new(Catalog::load(locales_dir, &language));
    *cache = Some((language, Arc::clone(&catalog)));
    catalog
}

// ---------------------------------------------------------------------------------------------
// Boot
// ---------------------------------------------------------------------------------------------

/// Boot: builds the one install context over the production ports and installs it (SC2). Bounded: no file
/// is read or written, no process starts and nothing waits; the stores, the cache directory, the helper
/// check and the catalog open on first use. Call once, after `install_steamsvc`. `false` when it could not
/// be built (the channels then answer `steaminstall:not-ready`) or was already installed.
pub(crate) fn install_steaminstall(app: &AppHandle, user_data: &Path) -> bool {
    let Some(profile) = SidecarProfile::current() else {
        shell_eprintln!("[shell] steaminstall not installed: no home directory");
        return false;
    };
    let Some(home) = std::env::var("HOME")
        .ok()
        .or_else(|| std::env::var("USERPROFILE").ok())
        .filter(|h| !h.is_empty())
    else {
        shell_eprintln!("[shell] steaminstall not installed: no home directory");
        return false;
    };
    let Ok(app_data) = app.path().app_data_dir() else {
        shell_eprintln!("[shell] steaminstall not installed: no app data directory");
        return false;
    };
    let (app_root, asset_dir) = app_root_and_asset_dir(app);
    let locales_dir = app_root.join(asset_dir).join("locales");
    let manifest_cache_dir = app_data.join("depot-manifests");
    let ctx = InstallCtx {
        cm: Arc::new(ServicesInstallCm),
        owner: Arc::new(SteamlibOwner),
        poll: Arc::new(SteampollOps),
        safety: Arc::new(SafetyWire),
        jobs: Arc::new(ShellJobRunner {
            inner: DepotJobRunner {
                cache_dir: manifest_cache_dir.clone(),
            },
        }),
        frontend: Arc::new(ShellFrontend {
            emitter: TauriFrontendEmitter(app.clone()),
        }),
        opener: Arc::new(ShellOpener { app: app.clone() }),
        helper: Arc::new(ShellHelperRun {
            bundled: bundled_bridge_helper_path(app),
        }),
        acks: Arc::new(ShellPromptAcks {
            user_data: user_data.to_path_buf(),
        }),
        sleeper: Arc::new(RealSleeper),
        clock: Arc::new(SystemClock),
        paths: InstallPaths {
            home: PathBuf::from(home),
            user_data: user_data.to_path_buf(),
            manifest_cache_dir,
            locales_dir: locales_dir.clone(),
        },
        catalog: Arc::new(Catalog::default()),
        platform: host_platform(),
        shutdown: global().clone(),
    };
    let settings_profile = profile.clone();
    let settings_user_data = user_data.to_path_buf();
    set_op_env(Some(Arc::new(OpEnv {
        settings: Box::new(move || production_settings(&settings_profile, &settings_user_data)),
        catalog: Box::new(move || production_catalog(&profile, &locales_dir)),
    })));
    let installed = gamelib_steaminstall::ctx::install(Arc::new(ctx));
    shell_eprintln!(
        "[shell] steaminstall: {}",
        if installed {
            "context installed"
        } else {
            "context was already installed"
        }
    );
    installed
}

// ---------------------------------------------------------------------------------------------
// Sidecar EOF and exit (D-19)
// ---------------------------------------------------------------------------------------------

/// Cancels every native install run and every cancellable steaminstall op in flight: a cancel and no
/// wait. Each run then ends at its next check and drops its registrant; its depot job is the depot
/// registry's, which the caller's own drain waits for. Answers how many it cancelled.
pub(crate) fn cancel_install_runs() -> usize {
    gamelib_steaminstall::install::cancel_all() + gamelib_steaminstall::ops::cancel_all_tracked()
}

/// Sidecar stdout ended: no caller remains for any steaminstall run, so every one is cancelled, beside
/// `on_sidecar_eof_cancel_jobs`. Logs the count only.
pub(crate) fn on_sidecar_eof_cancel_installs() -> usize {
    let n = cancel_install_runs();
    shell_log(&format!("steam install runs cancelled on sidecar EOF: {n}"));
    n
}

// ---------------------------------------------------------------------------------------------
// The handlers
// ---------------------------------------------------------------------------------------------

/// The one context every install-crate op runs on: the installed context (`None` before the boot) with the
/// catalog in the profile's language, read now. Shared by the channel handlers and the bridge's in-process
/// depot port (95.2-17, WR-01), so a classified failure renders the same wherever the install was started.
pub(crate) fn op_ctx() -> Option<InstallCtx> {
    let env = op_env();
    gamelib_steaminstall::ctx::current().map(|installed| {
        let mut ctx = (*installed).clone();
        if let Some(env) = env.as_ref() {
            ctx.catalog = (env.catalog)();
        }
        ctx
    })
}

/// [`op_ctx`] and the settings, both read now.
fn op_ctx_and_settings() -> (Option<InstallCtx>, UpdateSettings) {
    (op_ctx(), op_settings().unwrap_or_default())
}

/// Runs `channel`'s crate op over the installed context, with the settings and the catalog read now.
/// Logs the channel and one outcome word.
fn run_op(channel: &str, args: &[Value]) -> Result<Value, String> {
    let (ctx, settings) = op_ctx_and_settings();
    let out = gamelib_steaminstall::ops::dispatch(channel, ctx.as_ref(), &settings, args);
    shell_eprintln!(
        "[shell] {channel}: {}",
        if out.is_ok() { "answered" } else { "refused" }
    );
    out
}

/// `steaminstall_handoff`: the setting-OFF hand-off to Steam (bounded by its own poll).
pub(crate) fn rpc_steaminstall_handoff(args: &[Value]) -> Result<Value, String> {
    SteaminstallHandoffArgs::from_args(args)?;
    run_op("steaminstall_handoff", args)
}

/// `steaminstall_cancel`: cancels the app's install run and its cancellable ops.
pub(crate) fn rpc_steaminstall_cancel(args: &[Value]) -> Result<Value, String> {
    SteaminstallCancelArgs::from_args(args)?;
    run_op("steaminstall_cancel", args)
}

/// `steaminstall_resume`: resumes an interrupted native install (runs a depot verify job).
pub(crate) fn rpc_steaminstall_resume(args: &[Value]) -> Result<Value, String> {
    SteaminstallResumeArgs::from_args(args)?;
    run_op("steaminstall_resume", args)
}

/// `steaminstall_delete_cancelled`: deletes the partial install a cancelled download left.
pub(crate) fn rpc_steaminstall_delete_cancelled(args: &[Value]) -> Result<Value, String> {
    SteaminstallDeleteCancelledArgs::from_args(args)?;
    run_op("steaminstall_delete_cancelled", args)
}

/// `steaminstall_queue_head_installed`: whether the queue head is already a current full install.
pub(crate) fn rpc_steaminstall_queue_head_installed(args: &[Value]) -> Result<Value, String> {
    SteaminstallQueueHeadInstalledArgs::from_args(args)?;
    run_op("steaminstall_queue_head_installed", args)
}

/// `steaminstall_detect_updates`: one update-detection pass.
pub(crate) fn rpc_steaminstall_detect_updates(args: &[Value]) -> Result<Value, String> {
    SteaminstallDetectUpdatesArgs::from_args(args)?;
    run_op("steaminstall_detect_updates", args)
}

/// `steaminstall_update_native`: updates a Steam-registered game through the native client.
pub(crate) fn rpc_steaminstall_update_native(args: &[Value]) -> Result<Value, String> {
    SteaminstallUpdateNativeArgs::from_args(args)?;
    run_op("steaminstall_update_native", args)
}

/// `steaminstall_update_prompt_plan`: the pre-launch update prompt's decision.
pub(crate) fn rpc_steaminstall_update_prompt_plan(args: &[Value]) -> Result<Value, String> {
    SteaminstallUpdatePromptPlanArgs::from_args(args)?;
    run_op("steaminstall_update_prompt_plan", args)
}

/// `steaminstall_update_prompt_answer`: records the prompt's answer.
pub(crate) fn rpc_steaminstall_update_prompt_answer(args: &[Value]) -> Result<Value, String> {
    SteaminstallUpdatePromptAnswerArgs::from_args(args)?;
    run_op("steaminstall_update_prompt_answer", args)
}

/// `steaminstall_uninstall_native`: one native-root uninstall.
pub(crate) fn rpc_steaminstall_uninstall_native(args: &[Value]) -> Result<Value, String> {
    SteaminstallUninstallNativeArgs::from_args(args)?;
    run_op("steaminstall_uninstall_native", args)
}

/// `steaminstall_validate`: verifies a Steam-registered game through Steam.
pub(crate) fn rpc_steaminstall_validate(args: &[Value]) -> Result<Value, String> {
    SteaminstallValidateArgs::from_args(args)?;
    run_op("steaminstall_validate", args)
}

/// `steaminstall_helper_request`: one InstallApp or MoveApp request through the bundled helper.
pub(crate) fn rpc_steaminstall_helper_request(args: &[Value]) -> Result<Value, String> {
    SteaminstallHelperRequestArgs::from_args(args)?;
    run_op("steaminstall_helper_request", args)
}

/// `steaminstall_library_targets`: the registered Steam libraries.
pub(crate) fn rpc_steaminstall_library_targets(args: &[Value]) -> Result<Value, String> {
    SteaminstallLibraryTargetsArgs::from_args(args)?;
    run_op("steaminstall_library_targets", args)
}

/// `steaminstall_read_acf_installdir`: an app's ACF installdir.
pub(crate) fn rpc_steaminstall_read_acf_installdir(args: &[Value]) -> Result<Value, String> {
    SteaminstallReadAcfInstalldirArgs::from_args(args)?;
    run_op("steaminstall_read_acf_installdir", args)
}

/// `steaminstall_prescreen`: the bridge's steam_api prescreen.
pub(crate) fn rpc_steaminstall_prescreen(args: &[Value]) -> Result<Value, String> {
    SteaminstallPrescreenArgs::from_args(args)?;
    run_op("steaminstall_prescreen", args)
}

// ---------------------------------------------------------------------------------------------
// The renderer's native reads (90.1-20, D-06, D-15): `nativeChannels.json` slice `steaminstall`
// ---------------------------------------------------------------------------------------------

/// The longest app id the renderer may send, in UTF-16 units (the old zod `nonEmptyString()`).
const READ_APP_ID_MAX: usize = 4096;

/// A rejected read argument: its JSON path and zod-vocabulary code, fixed literals only, never the
/// renderer's value.
type ReadRejection = (&'static str, &'static str);

/// `[appId, opts?]` as the sidecar took it (its zod tuple, then its handler): `appId` a string of 1 to
/// 4096 UTF-16 units; `opts` absent, `null`, or a strict object whose one member `option` is optional
/// and boolean. `Ok(None)` is an app id that is not all digits, which the TS handler answered `null`
/// without reading anything; `Ok(Some((appId, option)))` otherwise, `option` false when absent.
fn decode_app_read(
    args: &[Value],
    option: &'static str,
    option_path: &'static str,
) -> Result<Option<(String, bool)>, ReadRejection> {
    let app_id = match args {
        [] => return Err(("(args)", "too_small")),
        [_, _, _, ..] => return Err(("(args)", "too_big")),
        [Value::String(text), ..] => text,
        [_, ..] => return Err(("0", "invalid_type")),
    };
    let units = app_id.encode_utf16().count();
    if units == 0 {
        return Err(("0", "too_small"));
    }
    if units > READ_APP_ID_MAX {
        return Err(("0", "too_big"));
    }
    let chosen = match args.get(1) {
        None | Some(Value::Null) => false,
        Some(Value::Object(opts)) => {
            if opts.keys().any(|key| key != option) {
                return Err(("1", "unrecognized_keys"));
            }
            match opts.get(option) {
                None => false,
                Some(Value::Bool(chosen)) => *chosen,
                Some(_) => return Err((option_path, "invalid_type")),
            }
        }
        Some(_) => return Err(("1", "invalid_type")),
    };
    if !app_id.bytes().all(|b| b.is_ascii_digit()) {
        return Ok(None);
    }
    Ok(Some((app_id.clone(), chosen)))
}

/// Runs one crate read on a plain thread (the crate blocks on its ports and reaches the CM through
/// `asyncapi::call_blocking`; the steamlaunch and steamlib ports it can reach refuse inside a tokio runtime
/// context, which every blocking-pool worker carries), over the installed context with the settings and
/// catalog read now. `steaminstall:not-ready` before the boot; there is no sidecar fallback (D-06).
/// Logs the channel and one outcome word.
async fn run_native_read<F>(channel: &'static str, read: F) -> Result<Value, String>
where
    F: FnOnce(&InstallCtx, &UpdateSettings) -> Value + Send + 'static,
{
    let out = crate::native_router::on_plain_thread("steaminstall-native", move || {
        let (ctx, settings) = op_ctx_and_settings();
        let ctx = ctx.ok_or_else(|| gamelib_steaminstall::ops::NOT_READY.to_string())?;
        Ok(read(&ctx, &settings))
    })
    .await
    .and_then(|answer| answer);
    shell_eprintln!(
        "[shell] {channel}: {}",
        if out.is_ok() { "answered" } else { "refused" }
    );
    out
}

/// The native `getSteamUpdateInfo` handler (the game page's update row and the update confirm):
/// `update_info::get_update_info`, whose `SteamUpdateInfo` reply is byte-equal to the TS (D-15). Only
/// `computeSize` may take a signed-in lease (an explicit click, T-74-35); without it the read is
/// acquire-free.
pub(crate) fn get_steam_update_info(_ctx: Arc<NativeCtx>, args: Vec<Value>) -> NativeFuture {
    Box::pin(async move {
        const CHANNEL: &str = "getSteamUpdateInfo";
        let decoded = decode_app_read(&args, "computeSize", "1.computeSize")
            .map_err(|(path, code)| invalid_args(CHANNEL, &[path], &[code]))?;
        drop(args);
        let Some((app_id, compute_size)) = decoded else {
            return Ok(Value::Null);
        };
        run_native_read(CHANNEL, move |ctx, settings| {
            gamelib_steaminstall::update_info::get_update_info(
                ctx,
                settings,
                &gamelib_steaminstall::update_info::InfoArgs {
                    app_id,
                    compute_size,
                },
            )
        })
        .await
    })
}

/// The registered-copy `isNative` the opt-in read takes (`OptInArgs.isNative`, 90.1-17): the route's one
/// bottle-eligibility rule (`gamelib_steamlaunch::route::is_native`, `SteamGame.isNative()`) over the steamlib
/// owner's `steam_metadata` entry, read now. Before the owner is installed the entry reads as absent
/// (native), as the TS read an empty store.
fn registered_copy_is_native(app_id: &str) -> bool {
    let meta = gamelib_steamlib::dispatch::facade::current()
        .and_then(|owner| owner.metadata_entry(app_id))
        .map(|entry| entry.to_value());
    gamelib_steamlaunch::route::is_native(cfg!(target_os = "macos"), meta.as_ref())
}

/// The native `getSteamOptInDlc` handler (the install dialog and the Install tab): `opt_in::get_opt_in_dlc`,
/// whose `SteamOptInDlcInfo` reply is byte-equal to the TS (D-15). It never logs on: anonymous PICS
/// first, then a session that is already open (T-90.1-61). A Steam-registered copy's depot OS follows
/// its `isNative` verdict, read here from the steamlib metadata.
pub(crate) fn get_steam_opt_in_dlc(_ctx: Arc<NativeCtx>, args: Vec<Value>) -> NativeFuture {
    Box::pin(async move {
        const CHANNEL: &str = "getSteamOptInDlc";
        let decoded = decode_app_read(&args, "windowsBuild", "1.windowsBuild")
            .map_err(|(path, code)| invalid_args(CHANNEL, &[path], &[code]))?;
        drop(args);
        let Some((app_id, windows_build)) = decoded else {
            return Ok(Value::Null);
        };
        run_native_read(CHANNEL, move |ctx, _settings| {
            let is_native = Some(registered_copy_is_native(&app_id));
            gamelib_steaminstall::opt_in::get_opt_in_dlc(
                ctx,
                &gamelib_steaminstall::opt_in::OptInArgs {
                    app_id,
                    windows_build,
                    is_native,
                },
            )
        })
        .await
    })
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use gamelib_core::shutdown::Shutdown;
    use gamelib_steaminstall::ports::{Acquired, InstallCm, LibOwner, PollOps, SafetyOps, Sleeper};
    use serde_json::json;
    use std::sync::mpsc::Receiver;

    /// The install context and the op env are process-wide: tests that touch them take turns, and each
    /// starts with neither.
    static SLOT: Mutex<()> = Mutex::new(());

    /// `pub(crate)` for the bridge shell's boot test (95.3-05), which reads the install context and so takes this turn.
    pub(crate) fn turn() -> std::sync::MutexGuard<'static, ()> {
        let turn = SLOT.lock().unwrap_or_else(|e| e.into_inner());
        gamelib_steaminstall::ctx::reset_for_test();
        set_op_env(None);
        turn
    }

    /// What the process's install observer was told. The observer is set once per process, so every test of this binary
    /// shares the record and asks for its own app name.
    #[derive(Default)]
    struct Observed(Mutex<Vec<(String, Value)>>);

    impl gamelib_engine::install_observer::InstallObserver for Observed {
        fn progress(&self, app_name: &str, payload: &Value) {
            let mut seen = self.0.lock().unwrap();
            seen.push((app_name.to_string(), json!({ "progress": payload })));
        }

        fn awaiting_user(&self, app_name: &str, awaiting: bool) {
            let mut seen = self.0.lock().unwrap();
            seen.push((app_name.to_string(), json!({ "awaiting": awaiting })));
        }
    }

    fn observed(app_name: &str) -> Vec<Value> {
        let seen = recorder().0.lock().unwrap();
        let own = seen.iter().filter(|(app, _)| app == app_name);
        own.map(|(_, event)| event.clone()).collect()
    }

    fn recorder() -> &'static Arc<Observed> {
        static RECORDER: std::sync::OnceLock<Arc<Observed>> = std::sync::OnceLock::new();
        RECORDER.get_or_init(|| {
            let recorder = Arc::new(Observed::default());
            assert!(
                gamelib_engine::install_observer::set(recorder.clone()),
                "no other test of the shell sets the process's observer"
            );
            recorder
        })
    }

    #[test]
    fn a_progress_bus_event_reaches_the_install_observer_with_its_payload() {
        recorder();
        // A settled payload, which is framed to no sidecar and still reaches the observer.
        let payload = json!({
            "appName": "93081",
            "runner": "steam",
            "status": "done",
            "progress": { "percent": 41.5, "bytes": "1.00MB", "eta": "" },
        });
        assert_eq!(
            sidecar_progress_frame("progressUpdate-93081", payload.clone()),
            None
        );
        tap_install_observer("progressUpdate-93081", &payload);
        assert_eq!(observed("93081"), vec![json!({ "progress": payload })]);
    }

    #[test]
    fn an_awaiting_user_bus_event_reaches_the_install_observer() {
        recorder();
        tap_install_observer("installAwaitingUser-93082", &json!(true));
        tap_install_observer("installAwaitingUser-93082", &json!("not a boolean"));
        tap_install_observer("installAwaitingUser-93082", &json!(false));
        assert_eq!(
            observed("93082"),
            vec![json!({ "awaiting": true }), json!({ "awaiting": false })]
        );
    }

    #[test]
    fn any_other_bus_event_reaches_no_observer() {
        recorder();
        tap_install_observer(
            "gameStatusUpdate",
            &json!({ "appName": "93083", "status": "done" }),
        );
        assert!(observed("93083").is_empty());
        assert!(observed("gameStatusUpdate").is_empty());
    }

    #[test]
    fn the_shell_frontend_bus_taps_the_install_observer() {
        let source = include_str!("steaminstall_dispatch.rs");
        let wiring = [
            "    fn bus(&self, event: &str, payload: Value) {",
            "        tap_install_observer(event, &payload);",
            "        if let Some(frame) = sidecar_progress_frame(event, payload) {",
        ]
        .join("\n");
        assert!(source.contains(&wiring));
    }

    fn advance(status: &str) -> Value {
        json!({
            "appName": "70",
            "runner": "steam",
            "status": status,
            "progress": {
                "percent": 42,
                "bytes": "1.50GB",
                "eta": "00:01:00",
                "downSpeed": 12.5,
                "diskSpeed": 30
            }
        })
    }

    #[test]
    fn steaminstall_dispatch_sidecar_frame_forwards_a_progress_advance() {
        for status in ["installing", "repairing"] {
            let payload = advance(status);
            assert_eq!(
                sidecar_progress_frame("progressUpdate-70", payload.clone()),
                Some(progress_frame_payload("progressUpdate-70", payload)),
                "{status}"
            );
        }
    }

    #[test]
    fn steaminstall_dispatch_sidecar_frame_drops_what_the_sidecar_cannot_use() {
        let finishing = json!({
            "appName": "70", "runner": "steam", "status": "installing",
            "context": "steam-bridge-finishing"
        });
        let done = json!({ "appName": "70", "runner": "steam", "status": "done" });
        let redist = json!({ "appName": "70", "runner": "steam", "status": "redist" });
        let settled = json!({
            "appName": "70", "runner": "steam", "status": "done",
            "progress": { "percent": 0, "bytes": "0.00MB", "eta": "" }
        });
        assert_eq!(sidecar_progress_frame("gameStatusUpdate", finishing), None);
        assert_eq!(sidecar_progress_frame("gameStatusUpdate", done), None);
        assert_eq!(sidecar_progress_frame("gameStatusUpdate", redist), None);
        assert_eq!(sidecar_progress_frame("progressUpdate-70", settled), None);
    }

    /// The golden families whose recorded `bus` frames reach `ShellFrontend`, in the fixture's fixed order.
    const FRAME_FAMILIES: [(&str, &str); 4] = [
        (
            "steaminstall/progress",
            "crates/gamelib-steaminstall/tests/fixtures/golden/progress",
        ),
        (
            "steaminstall/resume_cancel",
            "crates/gamelib-steaminstall/tests/fixtures/golden/resume_cancel",
        ),
        (
            "steambridge/install_flow",
            "crates/gamelib-steambridge/tests/fixtures/golden/install_flow",
        ),
        (
            "steambridge/redist_run",
            "crates/gamelib-steambridge/tests/fixtures/golden/redist_run",
        ),
    ];

    /// Every `steps[].bus[]` entry of a golden family, in file-name order, as `(event, payload)`.
    fn recorded_bus(dir: &str) -> Vec<(String, Value)> {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join(dir);
        let mut files: Vec<PathBuf> = std::fs::read_dir(&root)
            .unwrap_or_else(|e| panic!("golden directory {dir} moved: {e}"))
            .map(|entry| entry.unwrap().path())
            .filter(|path| {
                path.extension().is_some_and(|ext| ext == "json")
                    && !matches!(
                        path.file_name().and_then(|name| name.to_str()),
                        Some("MANIFEST.json" | "deltas.json")
                    )
            })
            .collect();
        files.sort();
        let mut out = Vec::new();
        for file in files {
            let case: Value = serde_json::from_str(&std::fs::read_to_string(&file).unwrap())
                .unwrap_or_else(|e| panic!("{}: {e}", file.display()));
            for step in case["steps"].as_array().into_iter().flatten() {
                for entry in step["bus"].as_array().into_iter().flatten() {
                    let event = entry["event"].as_str().expect("bus event").to_string();
                    out.push((event, entry["payload"].clone()));
                }
            }
        }
        out
    }

    /// What the shell forwards and what it drops over the recorded bus frames of the bridge install, the redist
    /// runner, the depot progress mapper and the cancel-delete, written for the TS schema test (G-95.2-5).
    #[test]
    fn steaminstall_dispatch_sidecar_frames_over_the_recorded_corpus() {
        let mut framed: Vec<Value> = Vec::new();
        let mut dropped: Vec<Value> = Vec::new();
        for (family, dir) in FRAME_FAMILIES {
            let recorded = recorded_bus(dir);
            assert!(!recorded.is_empty(), "{family}: no recorded bus frame");
            for (event, payload) in recorded {
                let (list, frame) = match sidecar_progress_frame(&event, payload.clone()) {
                    Some(frame) => (&mut framed, frame),
                    None => (&mut dropped, progress_frame_payload(&event, payload)),
                };
                let entry = json!({ "family": family, "frame": frame });
                if !list.contains(&entry) {
                    list.push(entry);
                }
            }
        }
        let in_family = |list: &[Value], family: &str, keep: &dyn Fn(&Value) -> bool| {
            list.iter()
                .any(|e| e["family"] == family && keep(&e["frame"]["payload"]))
        };
        assert!(!framed.is_empty(), "nothing is framed");
        assert!(
            framed
                .iter()
                .all(|e| e["family"] == "steaminstall/progress"),
            "only the depot progress mapper is framed"
        );
        for (family, _) in &FRAME_FAMILIES[1..] {
            assert!(
                in_family(&dropped, family, &|_| true),
                "{family}: nothing dropped"
            );
        }
        let status = |want: &'static str| move |p: &Value| p["status"] == want;
        assert!(
            in_family(&dropped, "steambridge/install_flow", &|p| {
                p["status"] == "installing" && p["context"] == "steam-bridge-finishing"
            }),
            "the finishing frame is not dropped"
        );
        assert!(in_family(
            &dropped,
            "steambridge/install_flow",
            &status("done")
        ));
        assert!(in_family(
            &dropped,
            "steambridge/redist_run",
            &status("redist")
        ));
        assert!(in_family(
            &dropped,
            "steaminstall/resume_cancel",
            &status("done")
        ));

        let doc = json!({ "framed": framed, "dropped": dropped });
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join(
            "../src/backend/storeManagers/steam/session/__tests__/fixtures/steamInstallProgressFrames.json",
        );
        if std::env::var("GAMELIB_WRITE_STEAM_PROGRESS_FRAMES").as_deref() == Ok("1") {
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            let mut text = serde_json::to_string_pretty(&doc).unwrap();
            text.push('\n');
            std::fs::write(&path, text).unwrap();
            return;
        }
        // Compared as JSON values so a formatter pass over the file never makes it stale.
        let committed: Value = serde_json::from_str(&std::fs::read_to_string(&path).expect(
            "steamInstallProgressFrames.json is missing (GAMELIB_WRITE_STEAM_PROGRESS_FRAMES=1)",
        ))
        .unwrap();
        assert_eq!(
            doc, committed,
            "steamInstallProgressFrames.json is stale (GAMELIB_WRITE_STEAM_PROGRESS_FRAMES=1)"
        );
    }

    /// A CM whose client-ready answer is scripted, and which can hold that answer until released.
    struct FakeCm {
        ready: Value,
        entered: Mutex<Option<Sender<()>>>,
        release: Mutex<Option<Receiver<()>>>,
    }

    impl FakeCm {
        fn answering(ready: Value) -> FakeCm {
            FakeCm {
                ready,
                entered: Mutex::new(None),
                release: Mutex::new(None),
            }
        }
    }

    impl InstallCm for FakeCm {
        fn acquire(&self, _reason: &str, _app_name: Option<&str>) -> Acquired {
            Acquired::Refused {
                refusal: "not-signed-in".to_string(),
            }
        }
        fn acquire_open(&self, _reason: &str) -> Option<u32> {
            None
        }
        fn release(&self, _lease_id: u32) {}
        fn licenses(&self, _lease_id: u32) -> Result<Value, String> {
            Err("fake".to_string())
        }
        fn product_info(
            &self,
            _lease_id: u32,
            _apps: Vec<u32>,
            _packages: Vec<u32>,
            _incl_tokens: bool,
            _timeout: Option<Duration>,
        ) -> Result<Value, String> {
            Err("fake".to_string())
        }
        fn depot_key(&self, _lease_id: u32, _app_id: u32, _depot_id: u32) -> Result<Value, String> {
            Err("fake".to_string())
        }
        fn manifest_request_code(
            &self,
            _lease_id: u32,
            _app_id: u32,
            _depot_id: u32,
            _manifest_id: String,
            _branch: String,
        ) -> Result<Value, String> {
            Err("fake".to_string())
        }
        fn content_servers(&self, _lease_id: u32, _app_id: Option<u32>) -> Result<Value, String> {
            Err("fake".to_string())
        }
        fn anon_product_info(
            &self,
            _apps: Vec<u32>,
            _packages: Vec<u32>,
            _incl_tokens: bool,
            _timeout: Option<Duration>,
        ) -> Result<Value, String> {
            Err("fake".to_string())
        }
        fn ensure_client_ready(&self, _app_id: &str) -> Value {
            if let Some(entered) = self.entered.lock().unwrap().take() {
                let _ = entered.send(());
            }
            if let Some(release) = self.release.lock().unwrap().take() {
                let _ = release.recv_timeout(Duration::from_secs(30));
            }
            self.ready.clone()
        }
        fn persisted_steam_id64(&self) -> Option<String> {
            None
        }
    }

    struct NoOwner;
    impl LibOwner for NoOwner {
        fn op(&self, _op: &str, _args: Value) -> Result<Value, String> {
            Ok(Value::Null)
        }
        fn entry(&self, _app_id: &str) -> Option<Value> {
            None
        }
    }

    struct Refusing;
    impl PollOps for Refusing {
        fn op(&self, _op: &str, _args: Value) -> Result<Value, String> {
            Err("fake".to_string())
        }
    }
    impl SafetyOps for Refusing {
        fn op(&self, _op: &str, _args: Value) -> Result<Value, String> {
            Err("fake".to_string())
        }
    }
    impl JobRunner for Refusing {
        fn run(
            &self,
            _op: &str,
            _request: &Value,
            _host: Arc<dyn gamelib_depot::JobHost>,
        ) -> Result<Value, String> {
            Err("fake".to_string())
        }
        fn cancel(&self, _job_id: &str) -> bool {
            false
        }
    }
    impl Opener for Refusing {
        fn open(&self, _url: &str) -> Result<(), String> {
            Err("fake".to_string())
        }
    }
    impl HelperRun for Refusing {
        fn run(&self, _argv: Vec<String>, _timeout: Duration) -> HelperOutput {
            HelperOutput::default()
        }
    }
    impl PromptAcks for Refusing {
        fn get(&self, _app_id: &str) -> Option<String> {
            None
        }
        fn set(&self, _app_id: &str, _target_build: &str) -> Result<(), String> {
            Err("fake".to_string())
        }
    }
    impl Sleeper for Refusing {
        fn sleep(&self, _duration: Duration) {}
    }

    /// Records what the ops emit.
    #[derive(Default)]
    struct Recording {
        emits: Mutex<Vec<(String, Value)>>,
    }
    impl Frontend for Recording {
        fn emit(&self, channel: &str, payload: Value) {
            self.emits
                .lock()
                .unwrap()
                .push((channel.to_string(), payload));
        }
        fn bus(&self, event: &str, payload: Value) {
            self.emits
                .lock()
                .unwrap()
                .push((event.to_string(), payload));
        }
    }

    /// A context over the fakes, with its own `Shutdown` (a test cancelling never cancels the process's).
    fn fake_ctx(cm: Arc<FakeCm>, shutdown: Shutdown) -> InstallCtx {
        let refusing = Arc::new(Refusing);
        InstallCtx {
            cm,
            owner: Arc::new(NoOwner),
            poll: refusing.clone(),
            safety: refusing.clone(),
            jobs: refusing.clone(),
            frontend: Arc::new(Recording::default()),
            opener: refusing.clone(),
            helper: refusing.clone(),
            acks: refusing.clone(),
            sleeper: refusing,
            clock: Arc::new(SystemClock),
            paths: InstallPaths {
                home: PathBuf::from("/nonexistent-home"),
                user_data: PathBuf::from("/nonexistent-home/user-data"),
                manifest_cache_dir: PathBuf::from("/nonexistent-home/cache"),
                locales_dir: PathBuf::from("/nonexistent-home/locales"),
            },
            catalog: Arc::new(Catalog::default()),
            platform: host_platform(),
            shutdown,
        }
    }

    fn fixed_env() -> Arc<OpEnv> {
        Arc::new(OpEnv {
            settings: Box::new(|| UpdateSettings {
                default_steam_path: "/nonexistent-steam".to_string(),
                steam_bottle: Some(DEFAULT_STEAM_BOTTLE.to_string()),
            }),
            catalog: Box::new(|| Arc::new(Catalog::default())),
        })
    }

    /// Runs `f` on a plain thread, as the sidecar's rustInvoke worker does.
    fn on_plain_thread<T: Send + 'static>(f: impl FnOnce() -> T + Send + 'static) -> T {
        thread::spawn(f).join().expect("the op thread")
    }

    /// The not-signed-in text of the `de` catalog the WR-01 tests install (free of `&<>"'` so escaping cannot
    /// change it).
    pub(crate) const DE_NOT_SIGNED_IN: &str = "WR01 de: nicht angemeldet";

    /// A fake home holding `locales/de/gamelib.json` with the sentinel, and an op env whose catalog is that `de`
    /// catalog (the profile-language catalog the shell reads per call), over `fixed_env`'s settings.
    fn de_env() -> (gamelib_testutil::FakeHome, Arc<OpEnv>) {
        let home = gamelib_testutil::FakeHome::new("gamelib-wr01-");
        let locales = home.root().join("locales");
        std::fs::create_dir_all(locales.join("de")).expect("locales dir");
        std::fs::write(
            locales.join("de").join("gamelib.json"),
            format!(
                r#"{{"steam":{{"download":{{"error":{{"notSignedIn":"{DE_NOT_SIGNED_IN}"}}}}}}}}"#
            ),
        )
        .expect("de catalog");
        let env = Arc::new(OpEnv {
            settings: Box::new(|| UpdateSettings {
                default_steam_path: "/nonexistent-steam".to_string(),
                steam_bottle: Some(DEFAULT_STEAM_BOTTLE.to_string()),
            }),
            catalog: Box::new(move || Arc::new(Catalog::load(&locales, "de"))),
        });
        (home, env)
    }

    /// 95.3-05: the install-crate context over the fakes (its CM refuses every lease as not signed in) and the
    /// `de` op env, installed for the bridge shell's maintenance sentinel test. Holds this module's turn and the
    /// fake home for as long as the test keeps them.
    pub(crate) fn install_de_fixture() -> (
        std::sync::MutexGuard<'static, ()>,
        gamelib_testutil::FakeHome,
    ) {
        let turn = turn();
        let (home, env) = de_env();
        let cm = Arc::new(FakeCm::answering(json!({ "ready": true })));
        gamelib_steaminstall::ctx::install_for_test(Arc::new(fake_ctx(cm, Shutdown::new())));
        set_op_env(Some(env));
        (turn, home)
    }

    /// WR-01 (G-95.2-3): the bridge's in-process depot port classifies a refusal over the profile-language
    /// catalog, not the boot context's empty one.
    #[test]
    fn steaminstall_dispatch_bridge_depot_port_classifies_in_the_profile_language() {
        use gamelib_steambridge::install::ports::DepotInstall;
        let _turn = turn();
        let (_home, env) = de_env();
        let cm = Arc::new(FakeCm::answering(json!({ "ready": true })));
        gamelib_steaminstall::ctx::install_for_test(Arc::new(fake_ctx(cm, Shutdown::new())));
        set_op_env(Some(env));
        let answer = on_plain_thread(|| {
            crate::steambridge_dispatch::depot_port()
                .install(json!({ "appId": "1970001", "os": "macos" }))
        });
        assert_eq!(
            answer,
            Ok(json!({
                "result": {
                    "status": "error",
                    "error": DE_NOT_SIGNED_IN,
                    "errorAction": "signIn",
                }
            }))
        );
    }

    /// 96.4-06: the install's wire channel is retired; the op still runs in process (the native install route and the
    /// bridge's depot port run it), so these tests reach it through the crate's own dispatch, the entry the shell's
    /// handler used.
    fn install_op(args: &[Value]) -> Result<Value, String> {
        run_op("steaminstall_install", args)
    }

    /// The `steaminstall_install` channel and the bridge's depot port share one per-call context (`op_ctx`), so
    /// the same refusal renders identically under the same op env (G-95.2-3).
    #[test]
    fn steaminstall_dispatch_install_channel_and_bridge_depot_port_render_alike() {
        use gamelib_steambridge::install::ports::DepotInstall;
        let _turn = turn();
        let (_home, env) = de_env();
        let cm = Arc::new(FakeCm::answering(json!({ "ready": true })));
        gamelib_steaminstall::ctx::install_for_test(Arc::new(fake_ctx(cm, Shutdown::new())));
        set_op_env(Some(env));
        let args = json!({ "appId": "1970001", "os": "macos" });
        let via_channel = {
            let args = args.clone();
            on_plain_thread(move || install_op(&[args]))
        };
        let via_port =
            on_plain_thread(move || crate::steambridge_dispatch::depot_port().install(args));
        assert_eq!(via_channel, via_port);
        let answer = via_channel.expect("a classified answer");
        assert_eq!(answer["result"]["error"], json!(DE_NOT_SIGNED_IN));
        assert_eq!(answer["result"]["errorAction"], json!("signIn"));
    }

    /// Before the boot there is no context: the depot port answers the install crate's own not-ready.
    #[test]
    fn steaminstall_dispatch_bridge_depot_port_answers_not_ready_before_the_boot() {
        use gamelib_steambridge::install::ports::DepotInstall;
        let _turn = turn();
        let answer = crate::steambridge_dispatch::depot_port()
            .install(json!({ "appId": "70", "os": "macos" }));
        assert_eq!(
            answer,
            Err(gamelib_steaminstall::ops::NOT_READY.to_string())
        );
    }

    #[test]
    fn steaminstall_dispatch_install_answers_not_ready_before_the_boot() {
        let _turn = turn();
        let args = vec![json!({ "appId": "70", "os": "macos" })];
        assert_eq!(
            install_op(&args),
            Err(gamelib_steaminstall::ops::NOT_READY.to_string())
        );
    }

    #[test]
    fn steaminstall_dispatch_install_passes_a_scripted_result_through_unchanged() {
        let _turn = turn();
        let cm = Arc::new(FakeCm::answering(json!({
            "status": "needs-launch",
            "ready": false,
            "error": "scripted refusal",
        })));
        gamelib_steaminstall::ctx::install_for_test(Arc::new(fake_ctx(cm, Shutdown::new())));
        set_op_env(Some(fixed_env()));
        let answer =
            on_plain_thread(|| install_op(&[json!({ "appId": "1970001", "os": "macos" })]));
        assert_eq!(
            answer,
            Ok(json!({ "result": { "status": "error", "error": "scripted refusal" } }))
        );
    }

    #[test]
    fn steaminstall_dispatch_install_refuses_a_bad_payload_at_the_crate_decode() {
        let _turn = turn();
        let cm = Arc::new(FakeCm::answering(json!({ "ready": true })));
        gamelib_steaminstall::ctx::install_for_test(Arc::new(fake_ctx(cm, Shutdown::new())));
        // The crate refuses a wrong type, a missing member, an unknown member and an over-long id.
        for bad in [
            json!({ "appId": 70, "os": "macos" }),
            json!({ "os": "macos" }),
            json!({ "appId": "70", "os": "amiga" }),
            json!({ "appId": "70", "os": "macos", "extra": 1 }),
            json!({ "appId": "7".repeat(65), "os": "macos" }),
        ] {
            assert_eq!(
                install_op(&[bad]),
                Err("steaminstall_install:bad-args".to_string())
            );
        }
        assert_eq!(
            install_op(&[]),
            Err("steaminstall_install:bad-args".to_string())
        );
    }

    #[test]
    fn steaminstall_dispatch_progress_frame_and_frontend_args() {
        assert_eq!(
            progress_frame_payload("progressUpdate-70", json!({ "percent": 1 })),
            json!({ "event": "progressUpdate-70", "payload": { "percent": 1 } })
        );
        assert_eq!(frontend_args(json!([1, 2])), vec![json!(1), json!(2)]);
        assert_eq!(frontend_args(json!({ "a": 1 })), vec![json!({ "a": 1 })]);
    }

    /// The one bus event a real `ProgressMapper` sends for app "70" (1 MiB of 4 MiB, 1 of 4 files): its
    /// name and payload, before `ShellFrontend::bus` frames them.
    fn app_70_progress_bus_event() -> (String, Value) {
        use gamelib_core::clock::Clock;
        use gamelib_depot::job::JobEventBody;
        use gamelib_depot::JobEvent;
        use gamelib_steaminstall::progress::{ProgressMapper, ProgressOpts};

        struct FixedClock;
        impl Clock for FixedClock {
            fn now_ms(&self) -> u64 {
                1_000
            }
        }
        let recording = Arc::new(Recording::default());
        let mut mapper = ProgressMapper::new(
            "70",
            "steam",
            ProgressOpts::default(),
            recording.clone(),
            Arc::new(FixedClock),
        );
        mapper.on_event(&JobEvent {
            job_id: "j".to_string(),
            seq: 1,
            body: JobEventBody::Progress {
                done_bytes: 1_048_576,
                net_bytes: 1_048_576,
                total_bytes: 4_194_304,
                files_done: 1,
                files_total: 4,
                host: None,
                elapsed_ms: 0,
            },
        });
        let emits = recording.emits.lock().unwrap().clone();
        emits
            .iter()
            .find(|(name, _)| name.starts_with("progressUpdate-"))
            .cloned()
            .expect("one bus event")
    }

    /// 90.1-20: the bus event a real `ProgressMapper` sends, framed as `ShellFrontend::bus` frames it, has
    /// exactly the keys the sidecar's strict `steamInstallProgress` schema admits (`sidecarInternal.ts`):
    /// `progressUpdate-<digits>` naming the payload's app, `steam`, a status word, and the five bounded
    /// progress members. A key added here without the schema would drop every frame and starve the watchdog.
    #[test]
    fn steaminstall_dispatch_progress_frame_carries_the_schema_shape() {
        let (event, payload) = app_70_progress_bus_event();
        let frame = progress_frame_payload(&event, payload);
        let keys = |v: &Value| -> Vec<String> {
            let mut k: Vec<String> = v.as_object().expect("object").keys().cloned().collect();
            k.sort();
            k
        };
        assert_eq!(keys(&frame), ["event", "payload"]);
        assert_eq!(frame["event"], json!("progressUpdate-70"));
        assert_eq!(
            keys(&frame["payload"]),
            ["appName", "progress", "runner", "status"]
        );
        assert_eq!(frame["payload"]["appName"], json!("70"));
        assert_eq!(frame["payload"]["runner"], json!("steam"));
        assert_eq!(frame["payload"]["status"], json!("installing"));
        assert_eq!(
            keys(&frame["payload"]["progress"]),
            ["bytes", "diskSpeed", "downSpeed", "eta", "percent"]
        );
        assert_eq!(frame["payload"]["progress"]["percent"], json!(25));
    }

    /// G-90.1-2: this is the exact line `ShellFrontend::bus`'s frame becomes on the sidecar's stdin; it is
    /// pinned against the golden that `src/backend/sidecar/__tests__/steamInstallProgressWire.test.ts` feeds
    /// through the real sidecar transport, so neither side keeps its own copy of the contract.
    #[test]
    fn steaminstall_dispatch_progress_frame_matches_the_sidecar_golden_line() {
        let (event, payload) = app_70_progress_bus_event();
        // The request `engine_dispatch::send_frame_to_sidecar` builds; `id` is the `next_id` counter's
        // string form.
        let request = crate::SidecarRpcRequest {
            id: "1".to_string(),
            kind: "send",
            channel: PROGRESS_FRAME.to_string(),
            args: vec![progress_frame_payload(&event, payload)],
        };
        // `write_raw` writes this string, and `write_line` then adds the newline.
        let line = serde_json::to_string(&request).expect("serialises");
        assert!(!line.contains('\n'), "one line: {line}");
        let golden_path = Path::new(env!("CARGO_MANIFEST_DIR")).join(
            "crates/gamelib-steaminstall/tests/fixtures/sidecar_frame/steamInstallProgress.json",
        );
        let golden = std::fs::read_to_string(&golden_path)
            .unwrap_or_else(|e| panic!("golden unreadable ({e}); Rust's own line is: {line}"));
        assert!(
            !golden.contains('\r') && golden.matches('\n').count() == 1 && golden.ends_with('\n'),
            "the golden is one LF-terminated line; Rust's own line is: {line}"
        );
        // Value equality, not byte equality, on purpose: the sidecar JSON.parses the line, so key order is
        // not part of the contract, and a serde_json feature change that reorders keys must not turn this
        // test red.
        let golden_value: Value = serde_json::from_str(golden.trim_end_matches('\n'))
            .unwrap_or_else(|e| panic!("golden is not JSON ({e}); Rust's own line is: {line}"));
        assert_eq!(
            golden_value,
            serde_json::to_value(&request).expect("to_value"),
            "the golden drifted from Rust's own line: {line}"
        );
    }

    #[test]
    fn steaminstall_dispatch_helper_port_admits_only_the_helper_and_the_fixed_probes() {
        let helper = PathBuf::from("/Applications/GameLib.app/steam-bridge-helper");
        let argv = |words: &[&str]| words.iter().map(|w| w.to_string()).collect::<Vec<_>>();
        let helper_argv = vec![
            helper.to_string_lossy().into_owned(),
            "--steam-installapp".to_string(),
            "70".to_string(),
        ];
        assert_eq!(vet_spawn(&helper_argv, Some(&helper)), Some(Spawn::Helper));
        // Without a guarded helper, the same argv is refused.
        assert_eq!(vet_spawn(&helper_argv, None), None);
        assert_eq!(
            vet_spawn(&argv(&PROCESS_TABLE), Some(&helper)),
            Some(Spawn::ProcessTable)
        );
        assert_eq!(
            vet_spawn(&argv(&["/usr/bin/pgrep", "-x", "steam_osx"]), None),
            Some(Spawn::Probe)
        );
        // An absolute directory on this host: `/Volumes/Games` is not absolute on Windows.
        let games = if cfg!(windows) {
            "C:/Games"
        } else {
            "/Volumes/Games"
        };
        assert_eq!(
            vet_spawn(&argv(&["df", "-P", "-k", games]), None),
            Some(Spawn::Probe)
        );
        for refused in [
            argv(&[]),
            argv(&["/bin/sh", "-c", "true"]),
            argv(&["/bin/ps", "-A", "-ww", "-o", "args=", "-e"]),
            argv(&["/bin/ps", "aux"]),
            argv(&["df", "-P", "-k", "relative"]),
            argv(&["df", "-P", "-k", "/a", "/b"]),
            argv(&["/usr/bin/pgrep", "-x", "anything"]),
            argv(&["/tmp/steam-bridge-helper", "--steam-installapp", "70"]),
        ] {
            assert_eq!(vet_spawn(&refused, Some(&helper)), None, "{refused:?}");
        }
    }

    #[test]
    fn steaminstall_dispatch_helper_port_refuses_an_unbundled_helper_path() {
        let dir = std::env::temp_dir().join(format!(
            "gamelib-steaminstall-helper-{}",
            std::process::id()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let bundled = dir.join("steam-bridge-helper");
        std::fs::write(&bundled, b"").unwrap();
        assert_eq!(
            guarded_bundled_helper(Some(&bundled)),
            Some(bundled.clone())
        );
        assert_eq!(guarded_bundled_helper(None), None);
        assert_eq!(
            guarded_bundled_helper(Some(&dir.join("steam-bridge-helper-missing"))),
            None
        );
        assert_eq!(
            guarded_bundled_helper(Some(&dir.join("..").join("steam-bridge-helper"))),
            None
        );
        assert_eq!(
            guarded_bundled_helper(Some(Path::new("steam-bridge-helper"))),
            None
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn steaminstall_dispatch_helper_output_follows_the_port_contract() {
        let base = SpecOutput {
            code: Some(0),
            stdout: "out".to_string(),
            stderr: "err".to_string(),
            timed_out: false,
            cancelled: false,
            truncated: false,
            signal: None,
        };
        assert_eq!(helper_output(base.clone()).code, Some(0));
        for ended_early in [
            SpecOutput {
                code: None,
                timed_out: true,
                ..base.clone()
            },
            SpecOutput {
                code: None,
                cancelled: true,
                ..base.clone()
            },
            SpecOutput {
                truncated: true,
                ..base.clone()
            },
            SpecOutput {
                code: None,
                signal: Some(9),
                ..base.clone()
            },
        ] {
            let out = helper_output(ended_early);
            assert_eq!(out.code, None);
            assert_eq!(out.stdout, "out");
        }
        // A spawn that failed answers empty output: its stderr can name a path.
        let failed = helper_output(SpecOutput {
            code: None,
            stdout: String::new(),
            stderr: "spawn failed: /x".to_string(),
            ..base
        });
        assert!(failed == HelperOutput::default());
    }

    /// One handler.
    type Rpc = fn(&[Value]) -> Result<Value, String>;

    fn depot_opts() -> Value {
        json!({ "os": "windows", "targetSteamappsDir": "/b/steamapps", "installdir": "Game" })
    }

    /// Every channel's handler with a payload its generated Args accept.
    fn every_channel() -> Vec<(&'static str, Rpc, Vec<Value>)> {
        let app = || vec![json!({ "appId": "70" })];
        let acf = || vec![json!({ "steamappsDir": "/s/steamapps", "appId": "70" })];
        vec![
            ("steaminstall_cancel", rpc_steaminstall_cancel, app()),
            (
                "steaminstall_delete_cancelled",
                rpc_steaminstall_delete_cancelled,
                vec![json!({ "appId": "70", "knownInstalls": null, "protectedRoots": [] })],
            ),
            (
                "steaminstall_detect_updates",
                rpc_steaminstall_detect_updates,
                vec![json!({})],
            ),
            ("steaminstall_handoff", rpc_steaminstall_handoff, app()),
            (
                "steaminstall_helper_request",
                rpc_steaminstall_helper_request,
                vec![json!({ "kind": "install", "appId": "70" })],
            ),
            (
                "steaminstall_library_targets",
                rpc_steaminstall_library_targets,
                vec![],
            ),
            (
                "steaminstall_prescreen",
                rpc_steaminstall_prescreen,
                vec![json!({ "appId": "70", "opts": depot_opts() })],
            ),
            (
                "steaminstall_queue_head_installed",
                rpc_steaminstall_queue_head_installed,
                vec![json!({ "appId": "70", "params": { "path": "/x" } })],
            ),
            (
                "steaminstall_read_acf_installdir",
                rpc_steaminstall_read_acf_installdir,
                acf(),
            ),
            ("steaminstall_resume", rpc_steaminstall_resume, app()),
            (
                "steaminstall_uninstall_native",
                rpc_steaminstall_uninstall_native,
                vec![json!({ "appId": "70", "mode": "direct", "roots": { "steamRoot": "/s" } })],
            ),
            (
                "steaminstall_update_native",
                rpc_steaminstall_update_native,
                app(),
            ),
            (
                "steaminstall_update_prompt_answer",
                rpc_steaminstall_update_prompt_answer,
                vec![json!({ "appId": "70", "targetBuild": "12", "answer": "play-anyway" })],
            ),
            (
                "steaminstall_update_prompt_plan",
                rpc_steaminstall_update_prompt_plan,
                vec![json!({
                    "appId": "70",
                    "inFlight": false,
                    "queuedUpdate": false,
                    "queueRunning": false,
                })],
            ),
            ("steaminstall_validate", rpc_steaminstall_validate, app()),
        ]
    }

    #[test]
    fn steaminstall_dispatch_channels_are_the_ts_channels_and_name_crate_ops() {
        let mut generated: Vec<&str> = RustInvokeChannel::ALL
            .iter()
            .map(|c| c.as_str())
            .filter(|name| name.starts_with("steaminstall_"))
            .collect();
        generated.sort_unstable();
        // 96.4-06: a channel may be retired while its op stays for Rust's in-process callers, so the generated
        // channels are a subset of the crate's ops, not equal to them.
        assert!(
            generated
                .iter()
                .all(|name| gamelib_steaminstall::ops::OPS.contains(name)),
            "a generated steaminstall channel names no crate op"
        );
        // 95.1-20: 23 -> 22, steaminstall_shared_redist retired. 95.3-20: 22 -> 17, the five update and verify
        // channels (bridge_update_context, estimate_update, download_depots, verify, read_acf_installed_depots)
        // retired; the bridge crate calls their library functions in process.
        assert_eq!(gamelib_steaminstall::ops::OPS.len(), 17);
        // The TS constants, read from the source (`sanitize_installdir` is not a channel: the TS keeps a pure twin).
        let ts = include_str!("../../src/common/types/sidecarTransport.ts");
        let mut declared: Vec<&str> = ts
            .split('\'')
            .filter(|word| {
                word.starts_with("steaminstall_")
                    && word.bytes().all(|b| b.is_ascii_lowercase() || b == b'_')
            })
            .collect();
        declared.sort_unstable();
        declared.dedup();
        assert_eq!(declared, generated);
        let names: Vec<&str> = every_channel().iter().map(|(n, _, _)| *n).collect();
        assert_eq!(names, generated);
    }

    #[test]
    fn steaminstall_dispatch_every_channel_answers_not_ready_before_the_boot() {
        let _turn = turn();
        for (name, rpc, args) in every_channel() {
            assert_eq!(
                rpc(&args),
                Err(gamelib_steaminstall::ops::NOT_READY.to_string()),
                "{name}"
            );
        }
    }

    #[test]
    fn steaminstall_dispatch_routes_each_op_through_the_strict_crate_decode() {
        let _turn = turn();
        let cm = Arc::new(FakeCm::answering(json!({ "ready": true })));
        gamelib_steaminstall::ctx::install_for_test(Arc::new(fake_ctx(cm, Shutdown::new())));
        set_op_env(Some(fixed_env()));
        let bad = |name: &str| Err(format!("{name}:bad-args"));
        on_plain_thread(move || {
            // Answers that need no port: the crate's own words, passed through unchanged.
            assert_eq!(
                rpc_steaminstall_update_prompt_answer(&[json!({
                    "appId": "70",
                    "targetBuild": "12",
                    "answer": "play-anyway",
                })]),
                Ok(json!({ "kind": "launch" }))
            );
            // An absolute directory on this host: a `/`-rooted path is not absolute on Windows.
            let steamapps = if cfg!(windows) {
                "C:/nonexistent-home/steamapps"
            } else {
                "/nonexistent-home/steamapps"
            };
            assert_eq!(
                rpc_steaminstall_read_acf_installdir(&[json!({
                    "steamappsDir": steamapps,
                    "appId": "70",
                })]),
                Ok(Value::Null)
            );
            assert_eq!(
                rpc_steaminstall_cancel(&[json!({ "appId": "70" })]),
                Ok(json!(false))
            );
            // What the generated Args let through and the crate refuses.
            assert_eq!(
                rpc_steaminstall_read_acf_installdir(&[json!({
                    "steamappsDir": "relative/steamapps",
                    "appId": "70",
                })]),
                bad("steaminstall_read_acf_installdir")
            );
            assert_eq!(
                rpc_steaminstall_helper_request(&[json!({
                    "kind": "install",
                    "appId": "70",
                    "wait": true,
                })]),
                bad("steaminstall_helper_request")
            );
            assert_eq!(
                rpc_steaminstall_helper_request(&[json!({ "kind": "move", "appId": "70" })]),
                bad("steaminstall_helper_request")
            );
            let mut opts = depot_opts();
            opts["extra"] = json!(1);
            assert_eq!(
                rpc_steaminstall_prescreen(&[json!({ "appId": "70", "opts": opts })]),
                bad("steaminstall_prescreen")
            );
            assert_eq!(
                rpc_steaminstall_uninstall_native(&[json!({
                    "appId": "70",
                    "mode": "direct",
                    "roots": { "steamRoot": "/s", "extra": "/x" },
                })]),
                bad("steaminstall_uninstall_native")
            );
            assert_eq!(
                rpc_steaminstall_library_targets(&[json!({})]),
                bad("steaminstall_library_targets")
            );
            assert_eq!(
                rpc_steaminstall_detect_updates(&[json!({ "force": true, "extra": 1 })]),
                bad("steaminstall_detect_updates")
            );
        });
    }

    #[test]
    fn steaminstall_dispatch_path_bearing_args_redact_their_paths_in_debug() {
        let secret = "/secret/path";
        let opts = json!({
            "os": "windows",
            "targetSteamappsDir": secret,
            "installdir": "Game",
            "defaultSteamPath": secret,
        });
        let shown: Vec<String> = vec![
            format!(
                "{:?}",
                SteaminstallHandoffArgs::from_args(&[json!({ "appId": "70", "path": secret })])
            ),
            format!(
                "{:?}",
                SteaminstallDeleteCancelledArgs::from_args(&[json!({
                    "appId": "70",
                    "knownInstalls": [{ "key": "gog:1", "path": secret }],
                    "protectedRoots": [secret],
                })])
            ),
            format!(
                "{:?}",
                SteaminstallQueueHeadInstalledArgs::from_args(&[json!({
                    "appId": "70",
                    "params": { "path": secret },
                })])
            ),
            format!(
                "{:?}",
                SteaminstallUninstallNativeArgs::from_args(&[json!({
                    "appId": "70",
                    "mode": "gamelib",
                    "roots": {
                        "steamRoot": secret,
                        "bottleSteamappsRoot": secret,
                        "bridgeSteamappsRoot": secret,
                    },
                    "knownInstalls": [{ "key": "gog:1", "path": secret }],
                    "protectedRoots": [secret],
                })])
            ),
            format!(
                "{:?}",
                SteaminstallHelperRequestArgs::from_args(&[json!({
                    "kind": "move",
                    "appId": "70",
                    "libraryPath": secret,
                })])
            ),
            format!(
                "{:?}",
                SteaminstallReadAcfInstalldirArgs::from_args(&[json!({
                    "steamappsDir": secret,
                    "appId": "70",
                })])
            ),
            format!(
                "{:?}",
                SteaminstallPrescreenArgs::from_args(&[json!({ "appId": "70", "opts": opts })])
            ),
        ];
        for line in shown {
            assert!(line.starts_with("Ok("), "{line}");
            assert!(!line.contains(secret), "{line}");
            assert!(line.contains("<redacted>"), "{line}");
        }
    }

    #[test]
    fn steaminstall_dispatch_eof_cancel_reaches_a_run_and_its_registrant_is_released() {
        let _turn = turn();
        let (entered_tx, entered_rx) = mpsc_channel();
        let (release_tx, release_rx) = mpsc_channel();
        let cm = Arc::new(FakeCm {
            ready: json!({ "ready": true }),
            entered: Mutex::new(Some(entered_tx)),
            release: Mutex::new(Some(release_rx)),
        });
        let shutdown = Shutdown::new();
        gamelib_steaminstall::ctx::install_for_test(Arc::new(fake_ctx(cm, shutdown.clone())));
        set_op_env(Some(fixed_env()));
        let run = thread::spawn(|| install_op(&[json!({ "appId": "1970002", "os": "macos" })]));
        // The run is in flight: past its registry entry and its registrant, parked in the client check.
        entered_rx
            .recv_timeout(Duration::from_secs(30))
            .expect("the run reached the client check");
        assert!(gamelib_steaminstall::install::run_info("1970002").is_some());
        assert_eq!(on_sidecar_eof_cancel_installs(), 1);
        release_tx.send(()).expect("release the client check");
        let answer = run.join().expect("the op thread");
        assert_eq!(answer, Ok(json!({ "result": { "status": "abort" } })));
        assert!(gamelib_steaminstall::install::run_info("1970002").is_none());
        // The cancel came from the hook, not the shutdown token, and the run let its registrant go.
        assert!(!shutdown.token().is_cancelled());
        assert_eq!(shutdown.drain(Duration::ZERO), Vec::<&str>::new());
        // Nothing left to cancel.
        assert_eq!(cancel_install_runs(), 0);
    }

    /// Drives a native read handler to its answer, as the router's `sidecar_invoke` awaits it.
    fn native_read(
        handler: fn(Arc<NativeCtx>, Vec<Value>) -> NativeFuture,
        args: Vec<Value>,
    ) -> Result<Value, String> {
        struct NoHost;
        impl crate::native_router::NativeHost for NoHost {
            fn open_url(&self, _url: String) {}
            fn reveal_path(&self, _path: String) {}
        }
        let ctx = Arc::new(NativeCtx::for_tests(Arc::new(NoHost), None));
        tauri::async_runtime::block_on(handler(ctx, args))
    }

    /// The zod tuple and the TS handler the native read replaces (90.1-20): the shape is refused with
    /// the invalid-args marker naming a path and a code, never the value; a non-digit id answers null.
    #[test]
    fn steaminstall_dispatch_app_read_decodes_as_the_sidecar_did() {
        let decode = |args: Vec<Value>| decode_app_read(&args, "computeSize", "1.computeSize");
        assert_eq!(
            decode(vec![json!("570")]),
            Ok(Some(("570".to_string(), false)))
        );
        assert_eq!(
            decode(vec![json!("570"), Value::Null]),
            Ok(Some(("570".to_string(), false)))
        );
        assert_eq!(
            decode(vec![json!("570"), json!({})]),
            Ok(Some(("570".to_string(), false)))
        );
        assert_eq!(
            decode(vec![json!("570"), json!({ "computeSize": true })]),
            Ok(Some(("570".to_string(), true)))
        );
        assert_eq!(decode(vec![json!("57a")]), Ok(None));
        assert_eq!(decode(vec![json!("-1")]), Ok(None));
        assert_eq!(decode(vec![json!("x".repeat(4096))]), Ok(None));
        assert_eq!(decode(vec![]), Err(("(args)", "too_small")));
        assert_eq!(
            decode(vec![json!("570"), Value::Null, Value::Null]),
            Err(("(args)", "too_big"))
        );
        assert_eq!(decode(vec![json!(570)]), Err(("0", "invalid_type")));
        assert_eq!(decode(vec![Value::Null]), Err(("0", "invalid_type")));
        assert_eq!(decode(vec![json!("")]), Err(("0", "too_small")));
        assert_eq!(decode(vec![json!("x".repeat(4097))]), Err(("0", "too_big")));
        // UTF-16 units, as zod counts: 2049 astral characters are 4098 units.
        assert_eq!(
            decode(vec![json!("\u{1F600}".repeat(2049))]),
            Err(("0", "too_big"))
        );
        assert_eq!(
            decode(vec![json!("570"), json!("extra")]),
            Err(("1", "invalid_type"))
        );
        assert_eq!(
            decode(vec![json!("570"), json!({ "computeSize": "yes" })]),
            Err(("1.computeSize", "invalid_type"))
        );
        assert_eq!(
            decode(vec![
                json!("570"),
                json!({ "computeSize": true, "extra": 1 })
            ]),
            Err(("1", "unrecognized_keys"))
        );
    }

    #[test]
    fn steaminstall_dispatch_opt_in_dlc_null_for_a_non_digit_id_not_ready_before_boot() {
        let _turn = turn();
        assert_eq!(
            native_read(get_steam_opt_in_dlc, vec![json!("abc")]),
            Ok(Value::Null)
        );
        assert_eq!(
            native_read(
                get_steam_opt_in_dlc,
                vec![json!("570"), json!({ "windowsBuild": true })]
            ),
            Err(gamelib_steaminstall::ops::NOT_READY.to_string())
        );
        let refused = native_read(
            get_steam_opt_in_dlc,
            vec![json!("570"), json!({ "computeSize": true })],
        )
        .unwrap_err();
        assert!(refused.contains("getSteamOptInDlc"), "{refused}");
        assert!(refused.contains("unrecognized_keys"), "{refused}");
    }

    #[test]
    fn steaminstall_dispatch_update_info_null_for_a_non_digit_id_not_ready_before_boot() {
        let _turn = turn();
        // The TS handler's `null`, before anything is read: no context is needed.
        assert_eq!(
            native_read(get_steam_update_info, vec![json!("not-an-id")]),
            Ok(Value::Null)
        );
        assert_eq!(
            native_read(get_steam_update_info, vec![json!("570")]),
            Err(gamelib_steaminstall::ops::NOT_READY.to_string())
        );
        let refused = native_read(get_steam_update_info, vec![json!(570)]).unwrap_err();
        assert!(refused.contains("getSteamUpdateInfo"), "{refused}");
        assert!(!refused.contains("570"), "{refused}");
    }

    #[test]
    fn steaminstall_dispatch_settings_bottle_name_unsanitized_falls_back_to_the_default() {
        // IN-04: the stored name feeds cancel-delete's allow-list, the poll roots and the target-override
        // check. Anything `sanitize_bottle_name` would refuse or change answers the default bottle.
        for bad in [
            "../x",
            "..",
            "a/../../b",
            "a/b",
            "a\\b",
            "nul\0byte",
            "",
            "   ",
            " GameLibSteam ",
        ] {
            assert_eq!(
                steam_bottle_setting(Some(bad)),
                DEFAULT_STEAM_BOTTLE,
                "{bad:?}"
            );
        }
        assert_eq!(steam_bottle_setting(None), DEFAULT_STEAM_BOTTLE);
        // A clean stored name is kept as given.
        assert_eq!(steam_bottle_setting(Some("MyBottle")), "MyBottle");
        assert_eq!(steam_bottle_setting(Some("Steam 2")), "Steam 2");
    }

    #[test]
    fn probe_spec_bounds_the_process_table_apart_from_the_helper() {
        let t = Duration::from_secs(2);
        let table = probe_spec(Spawn::ProcessTable, "/bin/ps".to_string(), Vec::new(), t);
        assert_eq!(table.max_buffer, PROCESS_TABLE_STDOUT_CAP);
        assert!(table.replace_env && table.env.is_empty());
        for kind in [Spawn::Helper, Spawn::Probe] {
            let spec = probe_spec(kind, "x".to_string(), Vec::new(), t);
            assert_eq!(spec.max_buffer, HELPER_STDOUT_CAP, "{kind:?}");
            assert!(!spec.replace_env);
        }
        const _: () = assert!(PROCESS_TABLE_STDOUT_CAP > 197 * 1024 * 4);
    }

    /// Runs a spec through the real `gamelib-proc` runner, as `run_with` does.
    #[cfg(unix)]
    fn run_spec(spec: ProcSpec) -> SpecOutput {
        asyncapi::call_blocking(
            async move { gamelib_proc::spec::SpecProcRunner.run(spec, None).await },
        )
        .expect("the spec run")
    }

    #[cfg(unix)]
    #[test]
    fn process_table_cap_reads_a_256_kib_table_whole() {
        let script = "head -c 262144 /dev/zero | tr '\\000' a";
        let args = || vec!["-c".to_string(), script.to_string()];
        let t = Duration::from_secs(5);

        let whole = run_spec(probe_spec(
            Spawn::ProcessTable,
            "/bin/sh".to_string(),
            args(),
            t,
        ));
        assert!(!whole.truncated, "the 8 MiB bound keeps 256 KiB whole");
        assert_eq!(whole.stdout.len(), 262_144);

        // The regression witness: under the old 64 KiB bound the same read is cut.
        let mut old = probe_spec(Spawn::ProcessTable, "/bin/sh".to_string(), args(), t);
        old.max_buffer = HELPER_STDOUT_CAP;
        let cut = run_spec(old);
        assert!(cut.truncated, "the old bound truncates 256 KiB");
        assert_eq!(cut.stdout.len(), HELPER_STDOUT_CAP);
    }

    fn spec_out(tweak: impl FnOnce(&mut SpecOutput)) -> SpecOutput {
        let mut out = SpecOutput {
            code: Some(0),
            stdout: "out".to_string(),
            stderr: "err".to_string(),
            timed_out: false,
            cancelled: false,
            truncated: false,
            signal: None,
        };
        tweak(&mut out);
        out
    }

    #[test]
    fn explain_maps_each_spec_ending() {
        let spawn_failed = explain(spec_out(|o| {
            o.code = None;
            o.stdout.clear();
        }));
        assert_eq!(spawn_failed.failure, Some(HelperFailure::SpawnFailed));
        assert!(spawn_failed.output == HelperOutput::default());

        let timed_out = explain(spec_out(|o| {
            o.code = None;
            o.timed_out = true;
        }));
        assert_eq!(timed_out.failure, Some(HelperFailure::TimedOut));
        assert_eq!(timed_out.output.code, None);

        let cancelled = explain(spec_out(|o| {
            o.code = None;
            o.cancelled = true;
        }));
        assert_eq!(cancelled.failure, Some(HelperFailure::Cancelled));

        let killed = explain(spec_out(|o| {
            o.code = None;
            o.signal = Some(9);
        }));
        assert_eq!(killed.failure, Some(HelperFailure::Killed));

        let truncated = explain(spec_out(|o| o.truncated = true));
        assert_eq!(
            truncated.failure,
            Some(HelperFailure::Truncated { kept_bytes: 3 })
        );
        assert_eq!(truncated.output.code, None, "no code for a cut stdout");
        assert_eq!(truncated.output.stdout, "out", "the kept part is carried");

        let ended = explain(spec_out(|o| o.code = Some(2)));
        assert_eq!(ended.failure, None);
        assert_eq!(ended.output.code, Some(2));
        assert_eq!(ended.output.stdout, "out");
    }
}
