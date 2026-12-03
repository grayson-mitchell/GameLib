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
    Frontend, HelperOutput, HelperRun, InstallCtx, InstallPaths, JobRunner, Opener, PromptAcks,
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

/// The shell-only, ack-less frame a progress payload reaches the sidecar's bus on (the TS stall watchdog,
/// `appRuntime.events`): `{ event, payload }`, labels and counts only. The sidecar listener is 90.1-20's.
pub(crate) const PROGRESS_FRAME: &str = "steamInstallProgress";

/// The Steam account document, which holds the Steam bottle's name.
const STEAM_CONFIG_ROW: &str = "steam_store/config";
/// The "don't ask again for this build" acknowledgements (`updatePromptAck.ts`).
const PROMPT_ACK_ROW: &str = "store_cache/steam_update_prompt_ack";
/// The Steam bottle when none is stored (`DEFAULT_STEAM_BOTTLE_NAME`).
const DEFAULT_STEAM_BOTTLE: &str = "GameLibSteam";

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

/// What the renderer and the sidecar's bus see. A frame sent while no sidecar exists is dropped: it costs
/// one stall-watchdog tick, never a state.
pub(crate) struct ShellFrontend {
    emitter: TauriFrontendEmitter,
}

impl Frontend for ShellFrontend {
    fn emit(&self, channel: &str, payload: Value) {
        gamelib_core::emitter::FrontendEmitter::emit(
            &self.emitter,
            channel,
            frontend_args(payload),
        );
    }

    fn bus(&self, event: &str, payload: Value) {
        engine_dispatch::send_frame_to_sidecar(
            PROGRESS_FRAME,
            vec![progress_frame_payload(event, payload)],
        );
    }
}

/// Opens a `steam://` URL through the vetted opener (`open_external`'s scheme allowlist). The opener's own
/// error text is not carried: it can name the URL.
pub(crate) struct ShellOpener {
    app: AppHandle,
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
    if FIXED_PROBES.iter().any(|probe| *probe == words.as_slice()) {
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
    std::fs::canonicalize(p).ok().map(|_| p.to_path_buf())
}

/// The HelperRun contract on a finished spec run: `code` is `None` for a timeout, a cancel, a kill or a
/// stdout over the cap, and a spawn that failed answers empty output.
fn helper_output(out: SpecOutput) -> HelperOutput {
    let spawn_failed =
        out.code.is_none() && out.signal.is_none() && !out.timed_out && !out.cancelled;
    if spawn_failed {
        return HelperOutput::default();
    }
    let ended = !out.timed_out && !out.cancelled && !out.truncated;
    HelperOutput {
        stdout: out.stdout,
        stderr: out.stderr,
        code: if ended { out.code } else { None },
    }
}

/// Runs the bundled helper and the crate's fixed probes through `gamelib-proc` (`SpawnClass::Helper`,
/// reaped with GameLib, no console on Windows). Never a bare `Command`.
pub(crate) struct ShellHelperRun {
    bundled: Option<PathBuf>,
}

impl ShellHelperRun {
    fn run_with(
        &self,
        argv: Vec<String>,
        timeout: Duration,
        cancel: Option<&CancelToken>,
    ) -> HelperOutput {
        let helper = self.helper_path();
        let Some(kind) = vet_spawn(&argv, helper.as_deref()) else {
            shell_eprintln!(
                "[shell] steaminstall: refused a run that is neither the bundled helper nor a fixed probe"
            );
            return HelperOutput::default();
        };
        let mut parts = argv.into_iter();
        let program = parts.next().unwrap_or_default();
        let mut spec = ProcSpec::new(kind.label(), program);
        spec.argv = parts.collect();
        spec.timeout = Some(timeout);
        spec.max_buffer = HELPER_STDOUT_CAP;
        spec.hide_window = true;
        if kind == Spawn::ProcessTable {
            spec.replace_env = true;
            spec.env = Vec::new();
        }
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
        match asyncapi::call_blocking(async move {
            gamelib_proc::spec::SpecProcRunner.run(spec, None).await
        }) {
            Ok(out) => helper_output(out),
            Err(_) => HelperOutput::default(),
        }
    }
}

impl HelperRun for ShellHelperRun {
    fn run(&self, argv: Vec<String>, timeout: Duration) -> HelperOutput {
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
        self.run_with(argv, timeout, Some(cancel))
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

/// `defaultSteamPath` (the discovered Steam root when none is stored), without its `'` characters, as
/// `nativeSteamRoot` read it; and the Steam bottle's name (`wineCrossoverBottle`, else the default).
fn production_settings(profile: &SidecarProfile, user_data: &Path) -> UpdateSettings {
    let default_steam_path = profile
        .default_steam_path()
        .unwrap_or_else(|| gamelib_steamfiles::discover::discover_default().path)
        .replace('\'', "");
    let steam_bottle = open_store(user_data, STEAM_CONFIG_ROW)
        .and_then(|store| store.get("wineCrossoverBottle"))
        .and_then(|v| v.as_str().map(str::to_string))
        .filter(|name| !name.is_empty())
        .unwrap_or_else(|| DEFAULT_STEAM_BOTTLE.to_string());
    UpdateSettings {
        default_steam_path,
        steam_bottle: Some(steam_bottle),
    }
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
// The handlers
// ---------------------------------------------------------------------------------------------

/// Runs `channel`'s crate op over the installed context, with the settings and the catalog read now.
/// Logs the channel and one outcome word.
fn run_op(channel: &str, args: &[Value]) -> Result<Value, String> {
    let env = op_env();
    let ctx = gamelib_steaminstall::ctx::current().map(|installed| {
        let mut ctx = (*installed).clone();
        if let Some(env) = env.as_ref() {
            ctx.catalog = (env.catalog)();
        }
        ctx
    });
    let settings = env.map(|env| (env.settings)()).unwrap_or_default();
    let out = gamelib_steaminstall::ops::dispatch(channel, ctx.as_ref(), &settings, args);
    shell_eprintln!(
        "[shell] {channel}: {}",
        if out.is_ok() { "answered" } else { "refused" }
    );
    out
}

/// `steaminstall_install`: a native depot install, for the length of the download.
pub(crate) fn rpc_steaminstall_install(args: &[Value]) -> Result<Value, String> {
    SteaminstallInstallArgs::from_args(args)?;
    run_op("steaminstall_install", args)
}

#[cfg(test)]
mod tests {
    use super::*;
    use gamelib_core::shutdown::Shutdown;
    use gamelib_steaminstall::ports::{Acquired, InstallCm, LibOwner, PollOps, SafetyOps, Sleeper};
    use serde_json::json;
    use std::sync::mpsc::Receiver;

    /// The install context and the op env are process-wide: tests that touch them take turns, and each
    /// starts with neither.
    static SLOT: Mutex<()> = Mutex::new(());

    fn turn() -> std::sync::MutexGuard<'static, ()> {
        let turn = SLOT.lock().unwrap_or_else(|e| e.into_inner());
        gamelib_steaminstall::ctx::reset_for_test();
        set_op_env(None);
        turn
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

    #[test]
    fn steaminstall_dispatch_install_answers_not_ready_before_the_boot() {
        let _turn = turn();
        let args = vec![json!({ "appId": "70", "os": "macos" })];
        assert_eq!(
            rpc_steaminstall_install(&args),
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
        let answer = on_plain_thread(|| {
            rpc_steaminstall_install(&[json!({ "appId": "1970001", "os": "macos" })])
        });
        assert_eq!(
            answer,
            Ok(json!({ "result": { "status": "error", "error": "scripted refusal" } }))
        );
    }

    #[test]
    fn steaminstall_dispatch_install_refuses_a_bad_payload_at_both_decodes() {
        let _turn = turn();
        let cm = Arc::new(FakeCm::answering(json!({ "ready": true })));
        gamelib_steaminstall::ctx::install_for_test(Arc::new(fake_ctx(cm, Shutdown::new())));
        // The generated Args refuse a wrong type or a missing member.
        for bad in [
            vec![],
            vec![json!({ "appId": 70, "os": "macos" })],
            vec![json!({ "os": "macos" })],
            vec![json!({ "appId": "70", "os": "amiga" })],
        ] {
            assert!(rpc_steaminstall_install(&bad).is_err());
        }
        // The crate refuses what the generated Args let through: an unknown member and an over-long id.
        for bad in [
            json!({ "appId": "70", "os": "macos", "extra": 1 }),
            json!({ "appId": "7".repeat(65), "os": "macos" }),
        ] {
            assert_eq!(
                rpc_steaminstall_install(&[bad]),
                Err("steaminstall_install:bad-args".to_string())
            );
        }
    }

    #[test]
    fn steaminstall_dispatch_install_args_debug_redacts_paths() {
        let args = SteaminstallInstallArgs::from_args(&[json!({
            "appId": "70",
            "os": "windows",
            "targetSteamappsDirOverride": "/secret/bottle/steamapps",
            "installArgs": { "path": "/secret/library" },
        })])
        .expect("decodes");
        let shown = format!("{args:?}");
        assert!(!shown.contains("/secret"), "{shown}");
        assert!(shown.contains("<redacted>"));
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
        assert_eq!(
            vet_spawn(&argv(&["df", "-P", "-k", "/Volumes/Games"]), None),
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
}
