//! The shell's boot jobs (98.4-11, D-08): what the sidecar's boot sequence did with a live effect, run from `run_setup` with no
//! sidecar. The decisions and the lines are `gamelib_app::boot_jobs` (pinned to recordings of the TypeScript); this module
//! sequences the calls over a [`BootHost`].
//!
//! - **Release data.** Off Windows, once online, one bounded GET of the release document. A document that parses and names its
//!   `anticheatFiles` goes to the wine releases check, then to the anticheat data check; the anticheat download runs only when the
//!   status answer says the file is stale, and only once online again. A failure at any step is one warning line, never a boot
//!   failure.
//! - **Store-user reconcile.** Once online, the stored Epic `userInfo` is forgotten (through `gamelib-legendary`, never by writing the
//!   store from here) only when legendary answers exactly "not signed in".
//! - **Rosetta.** On macOS, one probe through `gamelib-proc` bounded at ten seconds, on a thread of its own; a failed probe shows the
//!   warning once (native box, OK only).
//! - **Boot lines.** The machine facts and the asset-root self-check, once.
//!
//! Bounds (the Rust shutdown contract): the online waits end after [`ONLINE_WAIT_BOUND`] or at shutdown, the GET at
//! `boot_jobs::RELEASES_FETCH_TIMEOUT_MS`, the probe at `boot_jobs::ROSETTA_PROBE_TIMEOUT_MS`; each job holds a shutdown registrant
//! for the length of its work and every thread is named. Nothing here blocks `run_setup`.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::thread::{self, JoinHandle};
use std::time::Duration;

use gamelib_app::boot_jobs::{
    self, AnticheatStep, AssetRootFacts, BootFacts, Reconcile, ReleasesPlan, RosettaProbe,
    RosettaPrompt,
};
use gamelib_app::{LogLevel, Platform};
use gamelib_log::{Level, Prefix};
use serde_json::{json, Value};

use crate::links_native::render_text;
use crate::native_router::{AppOp, NativeCtx};

/// How long a boot job waits for the network before it gives up with one line. The TypeScript waited for good; an unbounded wait
/// is boot work that never ends (the Rust shutdown contract), and half an hour covers a machine that boots offline and joins a
/// network a while later.
pub(crate) const ONLINE_WAIT_BOUND: Duration = Duration::from_secs(30 * 60);

/// The most bytes of release data read. The real document is a few kilobytes; a larger one is not read (T-98.4-31).
const RELEASE_DATA_MAX_BYTES: usize = 4 * 1024 * 1024;

/// The registrant and thread names of the jobs.
const JOB_RELEASES: &str = "boot-releases";
const JOB_ANTICHEAT_DOWNLOAD: &str = "boot-anticheat-download";
const JOB_RECONCILE: &str = "boot-reconcile";
const JOB_ROSETTA: &str = "boot-rosetta";
const JOB_LINES: &str = "boot-lines";

/// Which log prefix a line is written under.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Channel {
    Backend,
    WineDownloader,
}

/// The facts of the machine the boot line reports, owned.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct MachineFacts {
    /// Node's platform word: `darwin`, `win32` or `linux`.
    pub(crate) platform: &'static str,
    /// Node's architecture word: `x64` or `arm64`.
    pub(crate) arch: &'static str,
    pub(crate) os_release: String,
    pub(crate) cpu_model: Option<String>,
    pub(crate) cpu_count: usize,
    pub(crate) memory_bytes: u64,
}

/// What the boot jobs ask of the app. Production is [`ShellBootHost`]; a test hands a fake, so the jobs run with no network, no
/// sidecar, no engine and no dialog.
pub(crate) trait BootHost: Send + Sync + 'static {
    fn platform(&self) -> Platform;
    /// Runs `work` once the network is online, on a thread of its own, holding a registrant named `name` until it ends. Returns at
    /// once. After `bound` or at shutdown the wait ends and `work` is dropped.
    fn run_once_when_online(
        &self,
        name: &'static str,
        bound: Duration,
        work: Box<dyn FnOnce() + Send>,
    );
    /// Whether the app's exit has begun: a job starts no further step after it.
    fn exiting(&self) -> bool;
    /// One GET of the release document, bounded by `timeout`, parsed. `Err` is the failure as the log renders it; an exit
    /// that begins ends the wait with one.
    fn fetch_release_data(&self, url: &str, timeout: Duration) -> Result<Value, String>;
    /// The wine releases check, given the whole document.
    fn wine_releases_info_ready(&self, document: &Value) -> Result<Value, String>;
    /// The anticheat status question, given `{ latestFileHash }` or `{}`.
    fn anticheat_status(&self, args: &Value) -> Result<Value, String>;
    /// The anticheat data download.
    fn anticheat_download(&self) -> Result<Value, String>;
    /// Whether legendary is signed in (its `user.json` exists), as the plain answer.
    fn legendary_signed_in(&self) -> Result<Value, String>;
    /// Forgets the stored Epic `userInfo`.
    fn forget_stored_user(&self) -> Result<(), String>;
    /// The Rosetta availability probe, bounded. `Ok(None)` is a probe that could not start (Rosetta is not installed); `Err` is
    /// a probe the app's exit ended.
    fn probe_rosetta(&self) -> Result<Option<RosettaProbe>, String>;
    /// Shows the Rosetta warning (one OK button) and returns once it is dismissed.
    fn show_rosetta_warning(&self, prompt: &RosettaPrompt) -> Result<(), String>;
    fn machine_facts(&self) -> MachineFacts;
    /// The directory the runner binaries live under (`<public>/bin/...`), when the shell resolved one.
    fn public_dir(&self) -> Option<PathBuf>;
    /// Whether the runner binary or folder at `path` exists.
    fn path_exists(&self, path: &str) -> bool;
    fn log(&self, channel: Channel, level: LogLevel, line: &str);
}

/// Starts every boot job and returns the handles of the threads it started itself (the Rosetta probe and the boot lines); the jobs
/// that wait for the network are the host's. Called once from `run_setup`. Never blocks.
pub(crate) fn start(host: Arc<dyn BootHost>) -> Vec<JoinHandle<()>> {
    start_releases(&host);
    start_reconcile(&host);
    let mut handles = Vec::new();
    if host.platform() == Platform::Mac {
        spawn_job(JOB_ROSETTA, &host, rosetta_job, &mut handles);
    }
    spawn_job(JOB_LINES, &host, boot_lines_job, &mut handles);
    handles
}

/// Starts `job` on a thread named `name`; a thread that cannot start is one warning line.
fn spawn_job(
    name: &'static str,
    host: &Arc<dyn BootHost>,
    job: fn(&Arc<dyn BootHost>),
    handles: &mut Vec<JoinHandle<()>>,
) {
    let job_host = Arc::clone(host);
    match thread::Builder::new()
        .name(name.to_string())
        .spawn(move || job(&job_host))
    {
        Ok(handle) => handles.push(handle),
        Err(_) => host.log(
            Channel::Backend,
            LogLevel::Warning,
            &format!("[bootstrap] {name}: no thread, it was not run"),
        ),
    }
}

// ---- release data -----------------------------------------------------------------------------------------------------------

fn start_releases(host: &Arc<dyn BootHost>) {
    let ReleasesPlan::Fetch { url, timeout_ms } = boot_jobs::releases_plan(host.platform()) else {
        return;
    };
    let job_host = Arc::clone(host);
    host.run_once_when_online(
        JOB_RELEASES,
        ONLINE_WAIT_BOUND,
        Box::new(move || releases_job(&job_host, url, Duration::from_millis(timeout_ms))),
    );
}

/// Runs `work` unless the app's exit begins first, which drops it. The release job's thread holds a shutdown registrant, so a
/// fetch stalled on a half-open network would otherwise hold the exit for its whole drain budget (98.4 WR-04).
async fn unless_exiting<T>(
    token: &gamelib_launch::CancellationToken,
    work: impl std::future::Future<Output = Result<T, String>>,
) -> Result<T, String> {
    tokio::select! {
        biased;
        _ = token.cancelled() => Err("the app is exiting".to_string()),
        done = work => done,
    }
}

/// The fetch and its two consumers. Runs on the thread `run_once_when_online` gave it, already online.
fn releases_job(host: &Arc<dyn BootHost>, url: &str, timeout: Duration) {
    let data = match host.fetch_release_data(url, timeout) {
        Ok(data) => data,
        Err(error) => {
            host.log(
                Channel::Backend,
                LogLevel::Warning,
                &boot_jobs::fetch_failed_line(&error),
            );
            return;
        }
    };
    if host.exiting() {
        return;
    }
    let split = match boot_jobs::split_release_data(&data, host.platform()) {
        Ok(split) => split,
        Err(line) => {
            host.log(Channel::Backend, LogLevel::Warning, &line);
            return;
        }
    };
    // The wine listener subscribed first, so it runs first.
    host.log(
        Channel::Backend,
        LogLevel::Debug,
        boot_jobs::WINE_READY_LINE,
    );
    if let Err(error) = host.wine_releases_info_ready(&split.wine_args) {
        host.log(
            Channel::WineDownloader,
            LogLevel::Error,
            &boot_jobs::wine_check_failed_line(&error),
        );
    }
    if host.exiting() {
        return;
    }
    host.log(
        Channel::Backend,
        LogLevel::Debug,
        boot_jobs::ANTICHEAT_READY_LINE,
    );
    let status = host.anticheat_status(&split.anticheat_status_args());
    match boot_jobs::anticheat_after_status(&status) {
        AnticheatStep::Stop => {}
        AnticheatStep::Warn(line) => host.log(Channel::Backend, LogLevel::Warning, &line),
        AnticheatStep::WaitThenDownload => {
            let download_host = Arc::clone(host);
            host.run_once_when_online(
                JOB_ANTICHEAT_DOWNLOAD,
                ONLINE_WAIT_BOUND,
                Box::new(move || {
                    let reply = download_host.anticheat_download();
                    if let Some(line) = boot_jobs::anticheat_after_download(&reply) {
                        download_host.log(Channel::Backend, LogLevel::Warning, &line);
                    }
                }),
            );
        }
    }
}

// ---- the store-user reconcile -----------------------------------------------------------------------------------------------

fn start_reconcile(host: &Arc<dyn BootHost>) {
    let job_host = Arc::clone(host);
    host.run_once_when_online(
        JOB_RECONCILE,
        ONLINE_WAIT_BOUND,
        Box::new(move || reconcile_job(&job_host)),
    );
}

fn reconcile_job(host: &Arc<dyn BootHost>) {
    match boot_jobs::reconcile(&host.legendary_signed_in()) {
        Reconcile::Keep => {}
        Reconcile::Warn(line) => host.log(Channel::Backend, LogLevel::Warning, &line),
        Reconcile::Remove => {
            // Verbatim and unprefixed of ours: a log search for the removal greps this exact text.
            host.log(
                Channel::Backend,
                LogLevel::Info,
                boot_jobs::USER_NOT_FOUND_LINE,
            );
            if let Err(error) = host.forget_stored_user() {
                host.log(
                    Channel::Backend,
                    LogLevel::Warning,
                    &boot_jobs::reconcile_failed_line(&error),
                );
            }
        }
    }
}

// ---- Rosetta ----------------------------------------------------------------------------------------------------------------

fn rosetta_job(host: &Arc<dyn BootHost>) {
    let probe = match host.probe_rosetta() {
        Ok(probe) => probe,
        Err(error) => {
            host.log(
                Channel::Backend,
                LogLevel::Warning,
                &boot_jobs::rosetta_failed_line(&error),
            );
            return;
        }
    };
    let decision = boot_jobs::rosetta(&probe);
    host.log(Channel::Backend, LogLevel::Info, decision.line);
    let Some(prompt) = decision.prompt else {
        return;
    };
    match host.show_rosetta_warning(&prompt) {
        Ok(()) => host.log(Channel::Backend, LogLevel::Info, prompt.then_line),
        Err(error) => host.log(
            Channel::Backend,
            LogLevel::Warning,
            &boot_jobs::rosetta_failed_line(&error),
        ),
    }
}

// ---- the boot lines ---------------------------------------------------------------------------------------------------------

fn boot_lines_job(host: &Arc<dyn BootHost>) {
    let machine = host.machine_facts();
    let facts = BootFacts {
        platform: machine.platform,
        arch: machine.arch,
        os_release: &machine.os_release,
        cpu_model: machine.cpu_model.as_deref(),
        cpu_count: machine.cpu_count,
        memory_bytes: machine.memory_bytes,
    };
    host.log(
        Channel::Backend,
        LogLevel::Info,
        &boot_jobs::boot_facts_line(&facts),
    );
    let public_dir = host.public_dir();
    let public_text = public_dir
        .as_deref()
        .map(|dir| dir.to_string_lossy().into_owned())
        .unwrap_or_default();
    let public_exists = public_dir
        .as_deref()
        .is_some_and(|dir| host.path_exists(&dir.to_string_lossy()));
    let asset_facts = AssetRootFacts {
        public_dir: &public_text,
        public_dir_exists: public_exists,
        platform: machine.platform,
        arch: machine.arch,
    };
    for (level, line) in boot_jobs::asset_root_lines(&asset_facts, &|path: &str| {
        public_dir.is_some() && host.path_exists(path)
    }) {
        host.log(Channel::Backend, level, &line);
    }
}

// ---- production -------------------------------------------------------------------------------------------------------------

/// The production [`BootHost`]: the connectivity owner, the in-process dispatch calls, `gamelib-proc` and the native box.
pub(crate) struct ShellBootHost {
    ctx: Arc<NativeCtx>,
}

impl ShellBootHost {
    pub(crate) fn new(ctx: Arc<NativeCtx>) -> ShellBootHost {
        ShellBootHost { ctx }
    }
}

fn level_of(level: LogLevel) -> Level {
    match level {
        LogLevel::Debug => Level::Debug,
        LogLevel::Info => Level::Info,
        LogLevel::Warning => Level::Warning,
        LogLevel::Error => Level::Error,
    }
}

fn prefix_of(channel: Channel) -> Prefix {
    match channel {
        Channel::Backend => Prefix::Backend,
        Channel::WineDownloader => Prefix::WineDownloader,
    }
}

/// The GET: bounded by `timeout` as a whole, a success status, at most [`RELEASE_DATA_MAX_BYTES`] read, then parsed. The error text
/// carries no URL and no body.
async fn get_release_data(url: &str, timeout: Duration) -> Result<Value, String> {
    let client = reqwest::Client::builder()
        .timeout(timeout)
        .build()
        .map_err(|_| "the request could not be built".to_string())?;
    let mut response = client
        .get(url)
        .header(
            reqwest::header::USER_AGENT,
            format!(
                "GameLib/{} (+https://github.com/grayson-mitchell/GameLib)",
                crate::native_handlers::app_version()
            ),
        )
        .send()
        .await
        .map_err(|error| {
            if error.is_timeout() {
                "the request timed out".to_string()
            } else {
                "the request failed".to_string()
            }
        })?;
    if !response.status().is_success() {
        return Err(format!("status {}", response.status().as_u16()));
    }
    let mut body: Vec<u8> = Vec::new();
    loop {
        match response.chunk().await {
            Ok(Some(chunk)) => {
                body.extend_from_slice(&chunk);
                if body.len() > RELEASE_DATA_MAX_BYTES {
                    return Err("the release data is too large".to_string());
                }
            }
            Ok(None) => break,
            Err(_) => return Err("the response could not be read".to_string()),
        }
    }
    serde_json::from_slice(&body).map_err(|_| "the release data is not JSON".to_string())
}

impl BootHost for ShellBootHost {
    fn platform(&self) -> Platform {
        if cfg!(target_os = "macos") {
            Platform::Mac
        } else if cfg!(windows) {
            Platform::Windows
        } else {
            Platform::Linux
        }
    }

    fn run_once_when_online(
        &self,
        name: &'static str,
        bound: Duration,
        work: Box<dyn FnOnce() + Send>,
    ) {
        match crate::connectivity_native::owner() {
            Some(owner) => owner.run_once_when_online(name, bound, work),
            None => self.log(
                Channel::Backend,
                LogLevel::Warning,
                &format!(
                    "[bootstrap] {name}: the connectivity owner is not running, it was not run"
                ),
            ),
        }
    }

    fn exiting(&self) -> bool {
        gamelib_core::shutdown::global().token().is_cancelled()
    }

    fn fetch_release_data(&self, url: &str, timeout: Duration) -> Result<Value, String> {
        // Runs on the plain thread `run_once_when_online` made, so blocking on the shell's runtime is allowed.
        let token = gamelib_core::shutdown::global().token();
        tauri::async_runtime::block_on(unless_exiting(&token, get_release_data(url, timeout)))
    }

    fn wine_releases_info_ready(&self, document: &Value) -> Result<Value, String> {
        crate::wine_dispatch::rpc_wine_releases_info_ready(std::slice::from_ref(document))
    }

    fn anticheat_status(&self, args: &Value) -> Result<Value, String> {
        crate::info_dispatch::rpc_info_anticheat_status(std::slice::from_ref(args))
    }

    fn anticheat_download(&self) -> Result<Value, String> {
        crate::info_dispatch::rpc_info_anticheat_download(&[json!({})])
    }

    fn legendary_signed_in(&self) -> Result<Value, String> {
        crate::legendary_dispatch::rpc_legendary_is_logged_in(&[])
    }

    fn forget_stored_user(&self) -> Result<(), String> {
        let ctx = crate::legendary_dispatch::legendary_ctx()
            .ok_or_else(|| "legendary is not ready".to_string())?;
        if gamelib_legendary::auth::user_info::forget_stored_user_info(ctx) {
            Ok(())
        } else {
            Err("the stored account could not be removed".to_string())
        }
    }

    fn probe_rosetta(&self) -> Result<Option<RosettaProbe>, String> {
        use gamelib_core::process::ProcessRunner;
        let shutdown = gamelib_core::shutdown::global();
        // Held for exactly the probe's life.
        let _held = shutdown.register(JOB_ROSETTA);
        let token = shutdown.token();
        let runner = gamelib_proc::runner::ProcRunner::helper("rosetta");
        let argv: Vec<String> = boot_jobs::ROSETTA_PROBE_ARGS
            .iter()
            .map(|arg| (*arg).to_string())
            .collect();
        let timeout = Duration::from_millis(boot_jobs::ROSETTA_PROBE_TIMEOUT_MS);
        let out = tauri::async_runtime::block_on(async {
            tokio::select! {
                biased;
                _ = token.cancelled() => None,
                out = runner.run(boot_jobs::ROSETTA_PROBE_PROGRAM, argv, timeout) => Some(out),
            }
        });
        match out {
            None => Err("the app is exiting".to_string()),
            // A probe that did not start (Rosetta is absent), timed out or failed answers no exit code; the crate treats every
            // such answer as "not available".
            Some(out) => Ok(Some(RosettaProbe {
                exit_code: out.code,
                timed_out: false,
            })),
        }
    }

    fn show_rosetta_warning(&self, prompt: &RosettaPrompt) -> Result<(), String> {
        let catalog = crate::quit_native::production_catalog();
        let options = json!({
            "title": render_text(&catalog, &prompt.title),
            "message": render_text(&catalog, &prompt.message),
            "kind": "warning",
        });
        // One OK button: the call returns once it is dismissed.
        self.ctx
            .host
            .app_call(AppOp::DialogMessage, vec![options])
            .map(|_| ())
    }

    fn machine_facts(&self) -> MachineFacts {
        use gamelib_info::sysinfo::host::{HostEnv, HostFacts, RealHostFacts};
        let host = RealHostFacts::new(HostEnv::default());
        let models = host.cpu_models();
        MachineFacts {
            platform: if cfg!(target_os = "macos") {
                "darwin"
            } else if cfg!(windows) {
                "win32"
            } else {
                "linux"
            },
            arch: if cfg!(target_arch = "aarch64") {
                "arm64"
            } else if cfg!(target_arch = "x86_64") {
                "x64"
            } else {
                std::env::consts::ARCH
            },
            os_release: host.release(),
            cpu_model: models.first().cloned(),
            cpu_count: models.len(),
            memory_bytes: host.total_mem(),
        }
    }

    fn public_dir(&self) -> Option<PathBuf> {
        crate::info_dispatch::info_ctx().and_then(|ctx| ctx.paths.public_dir.clone())
    }

    fn path_exists(&self, path: &str) -> bool {
        // The Windows runners are `.exe` files; the line names the path without the extension, as it always has.
        Path::new(path).exists() || (cfg!(windows) && Path::new(&format!("{path}.exe")).exists())
    }

    fn log(&self, channel: Channel, level: LogLevel, line: &str) {
        gamelib_log::log(prefix_of(channel), level_of(level), line);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::Mutex;

    /// A job held until the network is back: its name and its work.
    type WaitingJob = (&'static str, Box<dyn FnOnce() + Send>);

    /// A fake host: scripted answers, every call recorded in order. `online` runs a waiting job at once; offline holds it (the test
    /// releases it with [`FakeHost::go_online`]).
    struct FakeHost {
        platform: Platform,
        online: bool,
        events: Mutex<Vec<String>>,
        lines: Mutex<Vec<(Channel, LogLevel, String)>>,
        waiting: Mutex<Vec<WaitingJob>>,
        fetch: Mutex<Result<Value, String>>,
        wine: Mutex<Result<Value, String>>,
        status: Mutex<Result<Value, String>>,
        download: Mutex<Result<Value, String>>,
        signed_in: Mutex<Result<Value, String>>,
        forget: Mutex<Result<(), String>>,
        rosetta: Mutex<Result<Option<RosettaProbe>, String>>,
        public_dir: Option<PathBuf>,
        missing: Mutex<Vec<String>>,
        /// The step (an event's first word) whose call begins the app's exit.
        exit_after: Option<&'static str>,
        exiting: AtomicBool,
    }

    impl FakeHost {
        fn new(platform: Platform) -> FakeHost {
            FakeHost {
                platform,
                online: true,
                events: Mutex::new(Vec::new()),
                lines: Mutex::new(Vec::new()),
                waiting: Mutex::new(Vec::new()),
                fetch: Mutex::new(Ok(release_document())),
                wine: Mutex::new(Ok(json!(null))),
                status: Mutex::new(Ok(json!({ "needed": false }))),
                download: Mutex::new(Ok(json!({ "written": true }))),
                signed_in: Mutex::new(Ok(json!(true))),
                forget: Mutex::new(Ok(())),
                rosetta: Mutex::new(Ok(Some(RosettaProbe {
                    exit_code: Some(0),
                    timed_out: false,
                }))),
                public_dir: Some(PathBuf::from("/app/public")),
                missing: Mutex::new(Vec::new()),
                exit_after: None,
                exiting: AtomicBool::new(false),
            }
        }

        fn note(&self, event: impl Into<String>) {
            let event = event.into();
            if self.exit_after == event.split(' ').next() {
                self.exiting.store(true, Ordering::SeqCst);
            }
            self.events.lock().unwrap().push(event);
        }

        fn events(&self) -> Vec<String> {
            self.events.lock().unwrap().clone()
        }

        fn lines(&self) -> Vec<String> {
            self.lines
                .lock()
                .unwrap()
                .iter()
                .map(|(_, _, line)| line.clone())
                .collect()
        }

        fn go_online(&self) {
            let held: Vec<_> = self.waiting.lock().unwrap().drain(..).collect();
            for (_, work) in held {
                work();
            }
        }
    }

    fn release_document() -> Value {
        json!({
            "anticheatFiles": { "shaMac": "mac-hash", "shaLinux": "linux-hash" },
            "linux": { "wine": [] },
        })
    }

    impl BootHost for FakeHost {
        fn platform(&self) -> Platform {
            self.platform
        }
        fn run_once_when_online(
            &self,
            name: &'static str,
            bound: Duration,
            work: Box<dyn FnOnce() + Send>,
        ) {
            self.note(format!("wait {name} {}s", bound.as_secs()));
            if self.online {
                work();
            } else {
                self.waiting.lock().unwrap().push((name, work));
            }
        }
        fn exiting(&self) -> bool {
            self.exiting.load(Ordering::SeqCst)
        }
        fn fetch_release_data(&self, url: &str, timeout: Duration) -> Result<Value, String> {
            self.note(format!("fetch {url} {}ms", timeout.as_millis()));
            self.fetch.lock().unwrap().clone()
        }
        fn wine_releases_info_ready(&self, document: &Value) -> Result<Value, String> {
            self.note(format!("wine {document}"));
            self.wine.lock().unwrap().clone()
        }
        fn anticheat_status(&self, args: &Value) -> Result<Value, String> {
            self.note(format!("status {args}"));
            self.status.lock().unwrap().clone()
        }
        fn anticheat_download(&self) -> Result<Value, String> {
            self.note("download");
            self.download.lock().unwrap().clone()
        }
        fn legendary_signed_in(&self) -> Result<Value, String> {
            self.note("signed-in?");
            self.signed_in.lock().unwrap().clone()
        }
        fn forget_stored_user(&self) -> Result<(), String> {
            self.note("forget");
            self.forget.lock().unwrap().clone()
        }
        fn probe_rosetta(&self) -> Result<Option<RosettaProbe>, String> {
            self.note("probe");
            self.rosetta.lock().unwrap().clone()
        }
        fn show_rosetta_warning(&self, prompt: &RosettaPrompt) -> Result<(), String> {
            self.note(format!(
                "dialog {} / {} / {}",
                prompt.title.key, prompt.message.key, prompt.button
            ));
            Ok(())
        }
        fn machine_facts(&self) -> MachineFacts {
            MachineFacts {
                platform: "linux",
                arch: "x64",
                os_release: "6.1".to_string(),
                cpu_model: Some("Test CPU".to_string()),
                cpu_count: 8,
                memory_bytes: 16 * 1024 * 1024 * 1024,
            }
        }
        fn public_dir(&self) -> Option<PathBuf> {
            self.public_dir.clone()
        }
        fn path_exists(&self, path: &str) -> bool {
            !self
                .missing
                .lock()
                .unwrap()
                .iter()
                .any(|gone| path.ends_with(gone.as_str()))
        }
        fn log(&self, channel: Channel, level: LogLevel, line: &str) {
            self.lines
                .lock()
                .unwrap()
                .push((channel, level, line.to_string()));
        }
    }

    fn run(host: &Arc<FakeHost>) {
        let as_host: Arc<dyn BootHost> = host.clone();
        for handle in start(as_host) {
            handle.join().unwrap();
        }
    }

    /// 98.4 WR-04: a stalled fetch ends with the exit, and no later step starts after it.
    #[test]
    fn a_release_fetch_ends_when_the_exit_begins() {
        let token = gamelib_launch::CancellationToken::new();
        let running = async_runtime_answer(&token, async { Ok::<_, String>(1) });
        assert_eq!(running, Ok(1));
        token.cancel();
        let stalled = async_runtime_answer(&token, std::future::pending::<Result<i32, String>>());
        assert_eq!(stalled, Err("the app is exiting".to_string()));
    }

    fn async_runtime_answer<T>(
        token: &gamelib_launch::CancellationToken,
        work: impl std::future::Future<Output = Result<T, String>>,
    ) -> Result<T, String> {
        tauri::async_runtime::block_on(unless_exiting(token, work))
    }

    #[test]
    fn no_release_step_starts_once_the_exit_has_begun() {
        for (exit_after, last) in [("fetch", "fetch "), ("wine", "wine ")] {
            let mut host = FakeHost::new(Platform::Linux);
            host.exit_after = Some(exit_after);
            let as_host: Arc<FakeHost> = Arc::new(host);
            let job: Arc<dyn BootHost> = as_host.clone();
            releases_job(&job, boot_jobs::RELEASES_URL, Duration::from_secs(30));
            let events = as_host.events();
            assert!(
                events.last().is_some_and(|event| event.starts_with(last)),
                "{exit_after}: {events:?}"
            );
        }
    }

    #[test]
    fn sidecar_absent_boot_release_data_reaches_both_consumers() {
        let host = Arc::new(FakeHost::new(Platform::Linux));
        run(&host);
        let events = host.events();
        assert!(
            events
                .iter()
                .any(|e| e == &format!("fetch {} 30000ms", boot_jobs::RELEASES_URL)),
            "{events:?}"
        );
        let wine = events.iter().position(|e| e.starts_with("wine ")).unwrap();
        let status = events
            .iter()
            .position(|e| e.starts_with("status "))
            .unwrap();
        assert!(
            wine < status,
            "wine first, as its listener subscribed first"
        );
        // The wine call got the whole recorded document, the status call this platform's hash.
        assert_eq!(events[wine], format!("wine {}", release_document()));
        assert_eq!(events[status], r#"status {"latestFileHash":"linux-hash"}"#);
        // The two ready lines are logged before their consumers.
        let lines = host.lines();
        assert!(lines.contains(&boot_jobs::WINE_READY_LINE.to_string()));
        assert!(lines.contains(&boot_jobs::ANTICHEAT_READY_LINE.to_string()));

        let mac = Arc::new(FakeHost::new(Platform::Mac));
        run(&mac);
        assert!(mac
            .events()
            .contains(&r#"status {"latestFileHash":"mac-hash"}"#.to_string()));
    }

    #[test]
    fn sidecar_absent_boot_nothing_is_fetched_on_windows() {
        let host = Arc::new(FakeHost::new(Platform::Windows));
        run(&host);
        let events = host.events();
        assert!(
            !events.iter().any(|e| e.starts_with("fetch")
                || e.starts_with("wine")
                || e.starts_with("status")),
            "{events:?}"
        );
        assert!(
            !events.iter().any(|e| e.contains(JOB_RELEASES)),
            "{events:?}"
        );
    }

    #[test]
    fn sidecar_absent_boot_failed_fetch_is_one_warning() {
        let host = Arc::new(FakeHost::new(Platform::Linux));
        *host.fetch.lock().unwrap() = Err("the request timed out".to_string());
        run(&host);
        let events = host.events();
        assert!(!events
            .iter()
            .any(|e| e.starts_with("wine") || e.starts_with("status")));
        let warnings: Vec<_> = host
            .lines
            .lock()
            .unwrap()
            .iter()
            .filter(|(_, level, _)| *level == LogLevel::Warning)
            .map(|(_, _, line)| line.clone())
            .collect();
        assert_eq!(
            warnings,
            vec![boot_jobs::fetch_failed_line("the request timed out")]
        );

        // A malformed document calls no consumer either (T-98.4-31).
        let bad = Arc::new(FakeHost::new(Platform::Linux));
        *bad.fetch.lock().unwrap() = Ok(json!({ "anticheatFiles": 7 }));
        run(&bad);
        assert!(!bad
            .events()
            .iter()
            .any(|e| e.starts_with("wine") || e.starts_with("status")));
    }

    #[test]
    fn sidecar_absent_boot_a_failing_consumer_is_a_line_and_the_other_still_runs() {
        let host = Arc::new(FakeHost::new(Platform::Linux));
        *host.wine.lock().unwrap() = Err("Error: boom".to_string());
        run(&host);
        assert!(host.events().iter().any(|e| e.starts_with("status ")));
        let lines = host.lines.lock().unwrap().clone();
        assert!(lines.contains(&(
            Channel::WineDownloader,
            LogLevel::Error,
            boot_jobs::wine_check_failed_line("Error: boom")
        )));
    }

    #[test]
    fn sidecar_absent_boot_anticheat_downloads_only_when_needed() {
        let current = Arc::new(FakeHost::new(Platform::Linux));
        run(&current);
        assert!(!current.events().iter().any(|e| e == "download"));

        let stale = Arc::new(FakeHost::new(Platform::Linux));
        *stale.status.lock().unwrap() = Ok(json!({ "needed": true }));
        run(&stale);
        let events = stale.events();
        let wait = events
            .iter()
            .position(|e| e.starts_with(&format!("wait {JOB_ANTICHEAT_DOWNLOAD}")))
            .expect("the download waits for the network");
        let download = events.iter().position(|e| e == "download").unwrap();
        assert!(wait < download);

        // Offline when the status answer arrives: nothing is downloaded until the network is back.
        let mut offline_host = FakeHost::new(Platform::Linux);
        offline_host.online = false;
        *offline_host.status.lock().unwrap() = Ok(json!({ "needed": true }));
        let offline = Arc::new(offline_host);
        run(&offline);
        assert!(
            !offline.events().iter().any(|e| e.starts_with("fetch")),
            "the fetch waits too"
        );
        offline.go_online(); // the fetch, and with it the status question, now run
        assert!(
            !offline.events().iter().any(|e| e == "download"),
            "the download waits again"
        );
        offline.go_online();
        assert!(offline.events().iter().any(|e| e == "download"));

        // A download that wrote nothing is one warning line; one that wrote is silent.
        let failing = Arc::new(FakeHost::new(Platform::Linux));
        *failing.status.lock().unwrap() = Ok(json!({ "needed": true }));
        *failing.download.lock().unwrap() = Ok(json!({ "written": false, "warning": "no space" }));
        run(&failing);
        assert!(failing.lines().contains(&"no space".to_string()));
    }

    #[test]
    fn sidecar_absent_boot_every_wait_is_bounded() {
        let host = Arc::new(FakeHost::new(Platform::Linux));
        *host.status.lock().unwrap() = Ok(json!({ "needed": true }));
        run(&host);
        let waits: Vec<_> = host
            .events()
            .into_iter()
            .filter(|e| e.starts_with("wait "))
            .collect();
        assert_eq!(waits.len(), 3, "{waits:?}");
        assert!(waits
            .iter()
            .all(|wait| wait.ends_with(&format!("{}s", ONLINE_WAIT_BOUND.as_secs()))));
        assert!(ONLINE_WAIT_BOUND > Duration::ZERO);
    }

    #[test]
    fn sidecar_absent_boot_reconcile_forgets_the_user_only_when_signed_out() {
        let signed_out = Arc::new(FakeHost::new(Platform::Linux));
        *signed_out.signed_in.lock().unwrap() = Ok(json!(false));
        run(&signed_out);
        assert_eq!(
            signed_out
                .events()
                .iter()
                .filter(|e| *e == "forget")
                .count(),
            1
        );
        assert!(signed_out
            .lines()
            .contains(&"User Not Found, removing it from Store".to_string()));

        let signed_in = Arc::new(FakeHost::new(Platform::Linux));
        run(&signed_in);
        assert!(!signed_in.events().iter().any(|e| e == "forget"));
        assert!(!signed_in
            .lines()
            .contains(&"User Not Found, removing it from Store".to_string()));

        // A rejected question or an answer that is not a plain `false` leaves the account alone.
        for answer in [Err("x".to_string()), Ok(json!(null)), Ok(json!("false"))] {
            let host = Arc::new(FakeHost::new(Platform::Linux));
            *host.signed_in.lock().unwrap() = answer;
            run(&host);
            assert!(!host.events().iter().any(|e| e == "forget"));
        }
    }

    #[test]
    fn sidecar_absent_boot_a_failed_forget_is_a_warning() {
        let host = Arc::new(FakeHost::new(Platform::Linux));
        *host.signed_in.lock().unwrap() = Ok(json!(false));
        *host.forget.lock().unwrap() = Err("the stored account could not be removed".to_string());
        run(&host);
        assert!(host
            .lines()
            .iter()
            .any(|line| line.starts_with("[bootstrap] reconcileStoreUsersWhenOnline")));
    }

    #[test]
    fn sidecar_absent_boot_rosetta_failure_shows_the_warning_once() {
        let missing = Arc::new(FakeHost::new(Platform::Mac));
        *missing.rosetta.lock().unwrap() = Ok(None);
        run(&missing);
        let dialogs: Vec<_> = missing
            .events()
            .into_iter()
            .filter(|e| e.starts_with("dialog "))
            .collect();
        assert_eq!(
            dialogs,
            vec!["dialog box.warning.rosetta.title / box.warning.rosetta.message / OK".to_string()]
        );
        let lines = missing.lines();
        assert!(lines.contains(&"Rosetta is not available on this system.".to_string()));
        assert!(lines
            .iter()
            .any(|line| line.starts_with("Rosetta is not available, install it with")));

        // A probe that answered non-zero prompts too; a passing one does not.
        let failing = Arc::new(FakeHost::new(Platform::Mac));
        *failing.rosetta.lock().unwrap() = Ok(Some(RosettaProbe {
            exit_code: Some(1),
            timed_out: false,
        }));
        run(&failing);
        assert_eq!(
            failing
                .events()
                .iter()
                .filter(|e| e.starts_with("dialog "))
                .count(),
            1
        );

        let passing = Arc::new(FakeHost::new(Platform::Mac));
        run(&passing);
        assert!(passing.events().iter().any(|e| e == "probe"));
        assert!(!passing.events().iter().any(|e| e.starts_with("dialog ")));
        assert!(passing
            .lines()
            .contains(&"Rosetta is available on this system.".to_string()));

        // An app exit during the probe is a warning line, never a prompt.
        let exiting = Arc::new(FakeHost::new(Platform::Mac));
        *exiting.rosetta.lock().unwrap() = Err("the app is exiting".to_string());
        run(&exiting);
        assert!(!exiting.events().iter().any(|e| e.starts_with("dialog ")));
    }

    #[test]
    fn sidecar_absent_boot_rosetta_never_runs_off_macos() {
        for platform in [Platform::Linux, Platform::Windows] {
            let host = Arc::new(FakeHost::new(platform));
            run(&host);
            assert!(!host
                .events()
                .iter()
                .any(|e| e == "probe" || e.starts_with("dialog")));
        }
    }

    #[test]
    fn sidecar_absent_boot_lines_match_the_crate_for_injected_facts() {
        let host = Arc::new(FakeHost::new(Platform::Linux));
        run(&host);
        let lines = host.lines();
        assert!(lines.contains(
            &"System facts: linux x64 6.1, CPU: Test CPU x8, memory: 16 GiB".to_string()
        ));
        assert!(
            lines.contains(&"[bootstrap] publicDir resolved=/app/public exists=true".to_string())
        );
        for name in boot_jobs::RUNNER_BINARIES {
            assert!(
                lines.contains(&format!(
                    "[bootstrap] runner binary {name} path=/app/public/bin/x64/linux/{name} exists=true"
                )),
                "{name}"
            );
        }
        assert!(!lines.iter().any(|line| line.contains("ASSET ROOT DEFECT")));
    }

    #[test]
    fn sidecar_absent_boot_a_missing_runner_logs_the_defect_once_without_the_word_sidecar() {
        let host = Arc::new(FakeHost::new(Platform::Linux));
        host.missing.lock().unwrap().push("/comet".to_string());
        run(&host);
        let defects: Vec<_> = host
            .lines
            .lock()
            .unwrap()
            .iter()
            .filter(|(_, _, line)| line.contains("ASSET ROOT DEFECT"))
            .cloned()
            .collect();
        assert_eq!(defects.len(), 1);
        assert_eq!(defects[0].1, LogLevel::Error);
        assert!(!defects[0].2.to_lowercase().contains("sidecar"));

        // No resolved public directory is a defect too, never a panic.
        let mut none = FakeHost::new(Platform::Linux);
        none.public_dir = None;
        let none = Arc::new(none);
        run(&none);
        assert_eq!(
            none.lines()
                .iter()
                .filter(|line| line.contains("ASSET ROOT DEFECT"))
                .count(),
            1
        );
    }

    /// The boot jobs hold no sidecar: the word for the sidecar's state never appears in this file, outside this test's own spelling of it.
    #[test]
    fn sidecar_absent_boot_never_names_the_sidecar_state() {
        let source = include_str!("boot_native.rs");
        let word = ["Sidecar", "State"].concat();
        assert_eq!(source.matches(&word).count(), 0);
    }
}
