//! The EOS overlay operations of `eos_overlay/eos_overlay.ts`, as crate ops (Phase 91, D-06, D-13): `getStatus`,
//! `getLatestVersion`, `updateInfo`, `install`, `remove`, `enable`, `disable` and `isEnabled`, each equal to the TS on
//! macOS, Windows and Linux for every recorded `golden/eos` case.
//!
//! The overlay is legendary's own `eos-overlay` subcommand run under one fixed abort id, the overlay's app name.
//! Two of its runs are probes that end themselves from inside the output handler, exactly as the TS did:
//!
//! - the install size probe (`eos-overlay install --path <default>`, no `-y`) is ended on the first `Download size:`
//!   line, and the size in bytes becomes the overlay's `current_download_size` in the per-app progress state;
//! - the enabled probe (`eos-overlay info`) reads its `Overlay enabled: (Yes|No)` line itself, buffered across chunks
//!   (D-54), and is ended once that line is seen.
//!
//! Both runs are observed (the call neither joins nor is joined to an identical one, Pitfall 14), and the end is the
//! runner seam's `abort_run`, whose production answer is `gamelib_launch::runner::call_runner::run_abort` over the
//! shared abort table. The `-y` install runs through the 91-14 [`ProgressSink`], so its progress reaches the renderer
//! and the TS install-stall watchdog's frame as an Epic install's does.
//!
//! D-07: the Wine prefix is looked up only on Linux, for a named app, through the Tauri-free [`GameSettingsSource`]
//! seam on the context. macOS and Windows run prefix-less. A folder without `user.reg` is not a valid prefix, and
//! `enable`, `disable` and `is_enabled` decline as the TS does.
//!
//! D-28: nothing here is run against a real `eos-overlay`: the replays use the scripted runner and the stub binary.
//!
//! A folder without `user.reg` is not a valid prefix: the panel's `enable`, `disable` and `is_enabled` then run nothing and answer as
//! the TS did, and (D-54) say so: a fixed warning in `gamelib.log` and one WARNING dialog through the UI seam (the TS carried an unacted
//! note to tell the user). A launch asks quietly ([`Report::Silent`]): a first launch has no prefix yet, and its own flow reports.
//!
//! A game whose settings have no `wineVersion` (the TS threw on its `.type`) uses the default Wine from the settings seam (D-54); the
//! lookup answers `<op>:settings-unavailable` only when the seam cannot say.

use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};

use gamelib_core::process::Pipe;
use gamelib_launch::runner::call_runner::{join_path, RunnerHost};
use gamelib_launch::runner::stream::{NullSink, OutputSink};
use gamelib_log::Level;
use regex::Regex;
use serde_json::{json, Map, Value};

use crate::command::LegendaryCommand;
use crate::ctx::{LegendaryCtx, Platform};
use crate::disk::{is_str, member, read_json};
use crate::game::{is_rooted, send_game_status};
use crate::library::ReadBounds;
use crate::parse::js;
use crate::parse::progress::Action;
use crate::progress_sink::ProgressSink;
use crate::runner::{run_legendary, RunError, RunOptions};

/// `eosOverlayAppName`: the abort id of every overlay run and the app the overlay's progress is kept under.
pub const EOS_OVERLAY_APP_NAME: &str = "98bc04bc842e4906993fd6d6644ffb8d";

/// Why an overlay operation did not answer the way the TS did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EosError {
    /// An exception the TS let escape (an unreadable or malformed state file, a proton game with no prefix).
    Failed,
    /// A Linux prefix lookup with no settings seam filled in (the shell fills it in 91.1).
    SettingsUnavailable,
    /// A run that could not start; the text is the runner's fixed one, never a path.
    Run(String),
    /// A run that printed nothing for the idle bound and was ended; the text is the runner's fixed one.
    TimedOut(String),
    /// An installed overlay whose `overlay_version.json` is still missing after the refresh: the user is probably
    /// not signed in to Epic any more (D-52b). Distinct from an empty version, which is an overlay with no version.
    NotSignedIn,
}

impl EosError {
    /// The text the op answers with.
    pub fn text(&self, op: &str) -> String {
        match self {
            EosError::Failed => format!("{op}:failed"),
            EosError::SettingsUnavailable => format!("{op}:settings-unavailable"),
            EosError::Run(text) | EosError::TimedOut(text) => text.clone(),
            EosError::NotSignedIn => format!("{op}:not-signed-in"),
        }
    }
}

impl From<RunError> for EosError {
    fn from(error: RunError) -> EosError {
        let text = error.text().to_string();
        match error {
            RunError::IdleTimeout(_) => EosError::TimedOut(text),
            _ => EosError::Run(text),
        }
    }
}

/// What `install` answers when the size probe ended without a `Download size:` line and without an error of its own.
pub const NO_INSTALL_SIZE_TEXT: &str = "Could not read the EOS Overlay install size";

/// The default install location as legendary is given it (`<toolsPath>/eos_overlay`).
fn default_install_path(ctx: &LegendaryCtx) -> String {
    ctx.paths
        .default_eos_overlay_dir
        .to_string_lossy()
        .into_owned()
}

/// `isInstalled`: `overlay_install.json` exists.
pub fn is_installed(ctx: &LegendaryCtx) -> bool {
    ctx.paths.overlay_install_json.exists()
}

/// `getStatus`: whether the overlay is installed and, when it is, the version and install path legendary recorded. A
/// path other than the default location is logged as a warning. `Err` is a file the TS threw on.
pub fn status(ctx: &LegendaryCtx) -> Result<Value, EosError> {
    if !is_installed(ctx) {
        return Ok(json!({ "isInstalled": false }));
    }
    let doc = read_json(&ctx.paths.overlay_install_json).map_err(|_| EosError::Failed)?;
    // `const { version, install_path } = JSON.parse(...)`: destructuring `null` is an exception.
    let version = member(Some(&doc), "version").map_err(|_| EosError::Failed)?;
    let install_path = member(Some(&doc), "install_path").map_err(|_| EosError::Failed)?;
    if !is_str(install_path, &default_install_path(ctx)) {
        ctx.log(
            Level::Warning,
            "EOS Overlay is not installed in default location, permission issues might arise",
        );
    }
    let mut out = Map::new();
    out.insert("isInstalled".into(), Value::Bool(true));
    // An `undefined` field is absent from what `JSON.stringify` writes.
    if let Some(version) = version {
        out.insert("version".into(), version.to_value());
    }
    if let Some(install_path) = install_path {
        out.insert("install_path".into(), install_path.to_value());
    }
    Ok(Value::Object(out))
}

/// The options of a run under the overlay's abort id that nobody watches.
fn plain_run(log_message_prefix: Option<&str>) -> RunOptions {
    RunOptions {
        abort_id: Some(EOS_OVERLAY_APP_NAME.to_string()),
        log_message_prefix: log_message_prefix.map(str::to_string),
        log_targets: Vec::new(),
        observe: false,
        skip_error_handler: false,
        idle_timeout: Some(ReadBounds::DEFAULT.idle),
        ..Default::default()
    }
}

/// The options of a run under the overlay's abort id that an output handler watches (and may end).
fn observed_run(log_message_prefix: &str) -> RunOptions {
    RunOptions {
        abort_id: Some(EOS_OVERLAY_APP_NAME.to_string()),
        log_message_prefix: Some(log_message_prefix.to_string()),
        log_targets: Vec::new(),
        observe: true,
        skip_error_handler: false,
        idle_timeout: Some(ReadBounds::DEFAULT.idle),
        ..Default::default()
    }
}

/// The same run with no bound on its silence: the install (its size probe included) and the removal work on the overlay's
/// files, may be quiet for long, and the user can end them. Every other overlay run only reads or flips a setting, one of them
/// on the Linux launch path, so it is ended when it goes silent (D-51, 91.2 review WR-06).
fn unbounded(options: RunOptions) -> RunOptions {
    RunOptions {
        idle_timeout: None,
        ..options
    }
}

/// `deps.aborts.call(eosOverlayAppName)` from inside a probe's output handler: through the runner seam, whose
/// production answer is the launch crate's `run_abort`.
fn abort_probe(ctx: &LegendaryCtx) {
    ctx.runner().abort_run(&ctx.launch, EOS_OVERLAY_APP_NAME);
}

/// `Download size: ([\d.]+) MiB`, with JS `\d` spelled as ASCII digits.
fn download_size_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(r"Download size: ([0-9.]+) MiB")
            .unwrap_or_else(|e| panic!("the download size pattern does not compile: {e}"))
    })
}

/// The size probe's output handler: the first `Download size:` line of a chunk sets the size (bytes) and ends the run.
struct SizeProbe {
    ctx: LegendaryCtx,
    /// The size in bytes the probe read, 0 until a line was seen.
    bytes: Mutex<f64>,
    /// Whether the probe printed a `Download size:` line at all.
    seen: AtomicBool,
}

impl SizeProbe {
    fn new(ctx: &LegendaryCtx) -> SizeProbe {
        SizeProbe {
            ctx: ctx.clone(),
            bytes: Mutex::new(0.0),
            seen: AtomicBool::new(false),
        }
    }

    fn seen(&self) -> bool {
        self.seen.load(Ordering::SeqCst)
    }

    fn bytes(&self) -> f64 {
        *self.bytes.lock().unwrap_or_else(|e| e.into_inner())
    }
}

impl OutputSink for SizeProbe {
    fn chunk(&self, _pipe: Pipe, text: &str) {
        let Some(size) = download_size_re()
            .captures(text)
            .and_then(|c| c.get(1))
            .map(|m| m.as_str())
        else {
            return;
        };
        // Output is in MiB, we want it in bytes.
        *self.bytes.lock().unwrap_or_else(|e| e.into_inner()) =
            js::parse_float(size) * 1024f64.powi(2);
        self.seen.store(true, Ordering::SeqCst);
        abort_probe(&self.ctx);
    }
}

/// A size in bytes as MiB, the unit of legendary's `Download size:` line and of the parser's `current_download_size`.
fn bytes_to_mib(bytes: f64) -> f64 {
    bytes / 1024f64.powi(2)
}

/// `install`: the renderer is told `installing` (`updating` when the overlay is installed), the size probe runs and is
/// ended from its handler, the size is set on the overlay's progress state, the `-y` install runs through the
/// progress sink, and the renderer is told how it ended (`done`, `error` or `canceled`). A probe with no size line stops the install
/// (`error`). Answers the install run's error text, if any.
pub async fn install(ctx: &LegendaryCtx, host: &RunnerHost) -> Result<Option<String>, EosError> {
    send_game_status(
        ctx,
        EOS_OVERLAY_APP_NAME,
        if is_installed(ctx) {
            "updating"
        } else {
            "installing"
        },
    );
    let path = default_install_path(ctx);

    // Run download without -y to get the install size.
    let probe = Arc::new(SizeProbe::new(ctx));
    let probe_sink: Arc<dyn OutputSink> = probe.clone();
    let probe_run = run_legendary(
        ctx,
        &LegendaryCommand::eos_overlay("install").text("--path", &path),
        unbounded(observed_run("Getting EOS Overlay install size")),
        host,
        probe_sink,
    )
    .await?;
    // A probe that printed no `Download size:` line is not ended from its handler and leaves nothing to install against. The TS went on
    // with a size of 0, so the `-y` run sent no progress and the install ended `done` all the same; here the install stops with the probe's
    // own error (or the fixed text) and the renderer is told `error`, or `canceled` when the probe was ended from outside (todo
    // 2026-12-02-legendary-eos-install-with-no-size-line-sends-no-progress-and-a-failed-install-still-ends-done, delta
    // `eos-install-ends-with-the-status-it-had`).
    if !probe.seen() {
        if probe_run.abort == Some(true) {
            send_game_status(ctx, EOS_OVERLAY_APP_NAME, "canceled");
            return Ok(None);
        }
        send_game_status(ctx, EOS_OVERLAY_APP_NAME, "error");
        return Ok(Some(
            probe_run
                .error
                .unwrap_or_else(|| NO_INSTALL_SIZE_TEXT.to_string()),
        ));
    }
    let download_size = probe.bytes();

    // The sink starts the run, which gives the overlay a fresh parser state, so the size is set after it (a size set first would be
    // the previous run's to clear).
    let progress = Arc::new(ProgressSink::new(
        ctx,
        EOS_OVERLAY_APP_NAME,
        Action::Installing,
        download_size,
    ));
    let sink: Arc<dyn OutputSink> = progress.clone();

    // The EOS Overlay doesn't support Ctrl-C-pausing, so it's fine to just do this. The parser keeps `current_download_size` in MiB (the
    // unit of the `Download size:` line it reads), so the probe's bytes are converted: one unit in the one field (todo
    // 2026-12-02-legendary-eos-install-keeps-two-download-sizes-in-one-field, delta `eos-install-keeps-the-size-in-mib`).
    ctx.progress()
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .entry(EOS_OVERLAY_APP_NAME.to_string())
        .or_default()
        .set_current_download_size(bytes_to_mib(download_size));

    // And now actually install it.
    let res = run_legendary(
        ctx,
        &LegendaryCommand::eos_overlay("install")
            .flag("-y")
            .text("--path", &path),
        unbounded(observed_run("Installing EOS Overlay")),
        host,
        sink,
    )
    .await;
    progress.finish();
    let res = res?;

    // The renderer is told how the install ended: `canceled` for a run ended from outside, `error` for a run that failed, `done` otherwise.
    // The TS said `done` whatever happened (delta `eos-install-ends-with-the-status-it-had`).
    let status = if res.abort == Some(true) {
        "canceled"
    } else if res.error.is_some() {
        "error"
    } else {
        "done"
    };
    send_game_status(ctx, EOS_OVERLAY_APP_NAME, status);
    Ok(res.error)
}

/// `getLatestVersion`: `buildVersion` of `overlay_version.json` for an installed overlay (an overlay that is not installed answers an
/// empty version whatever the file holds). When the file is missing the overlay is asked for its status once (`updateInfo`) and a file still missing afterwards is an
/// error line and the distinct `<op>:not-signed-in` answer (D-52b: the TS answered an empty version, which the panel
/// could not tell from an overlay with no version; the renderer's call rejects and its failure branch shows it).
/// `Err` is a file the TS threw on.
pub async fn latest_version(ctx: &LegendaryCtx, host: &RunnerHost) -> Result<Value, EosError> {
    let version_file = &ctx.paths.overlay_version_json;
    // An overlay that is not installed has no latest version to offer, whatever a stale `overlay_version.json` left behind by an uninstalled
    // overlay still holds (the TS answered the file's version and only skipped the refresh; todo
    // 2026-12-02-legendary-eos-latest-version-reads-the-version-file-whether-or-not-the-overlay-is-installed, delta
    // `eos-latest-version-is-empty-when-not-installed`).
    if !is_installed(ctx) {
        return Ok(Value::String(String::new()));
    }
    if !version_file.exists() {
        update_info(ctx, host).await?;
        if !version_file.exists() {
            ctx.log(
                Level::Error,
                "EOS Overlay information not found after manual update. User is probably not logged in anymore",
            );
            return Err(EosError::NotSignedIn);
        }
    }
    let doc = read_json(version_file).map_err(|_| EosError::Failed)?;
    // `JSON.parse(...).data`, then `buildVersion` of `data`: both reads throw on `undefined` and `null`.
    let data = member(Some(&doc), "data").map_err(|_| EosError::Failed)?;
    let build = member(data, "buildVersion").map_err(|_| EosError::Failed)?;
    Ok(build.map_or(Value::Null, |v| v.to_value()))
}

/// `updateInfo`: legendary's `status` refreshes `overlay_version.json`. Without the overlay installed it does nothing at
/// all, so the run is skipped.
pub async fn update_info(ctx: &LegendaryCtx, host: &RunnerHost) -> Result<(), EosError> {
    if !is_installed(ctx) {
        return Ok(());
    }
    run_legendary(
        ctx,
        &LegendaryCommand::plain("status"),
        plain_run(Some("Updating EOS Overlay information")),
        host,
        Arc::new(NullSink),
    )
    .await?;
    Ok(())
}

/// `remove`: runs `eos-overlay remove -y` only for the literal boolean `true` (T-35-122, T-91-39). The destructive
/// action is gated over IPC, so a refusal is the default: `confirmed` is compared with `true`, never tested for
/// truthiness, and anything else (a string, a number, an object, nothing) is a warning and no run. A run that ended cleanly logs
/// `EOS Overlay removed` (Info, Legendary prefix).
pub async fn remove(
    ctx: &LegendaryCtx,
    host: &RunnerHost,
    confirmed: Option<&Value>,
) -> Result<bool, EosError> {
    if confirmed != Some(&Value::Bool(true)) {
        ctx.log(
            Level::Warning,
            "EOS Overlay removal refused: confirmation was not the literal `true`",
        );
        return Ok(false);
    }
    let run = run_legendary(
        ctx,
        &LegendaryCommand::eos_overlay("remove").flag("-y"),
        unbounded(plain_run(None)),
        host,
        Arc::new(NullSink),
    )
    .await?;
    // A remove that ran to its end leaves a line the live gate reads (delta `legendary-eos-remove-logs-its-end`; the TS logged nothing).
    if run.error.is_none() && run.abort != Some(true) {
        ctx.log(Level::Info, "EOS Overlay removed");
    }
    Ok(true)
}

/// What the Wine prefix lookup found.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Prefix {
    /// No prefix applies (not Linux, or no app name): the command carries no `--prefix`.
    None,
    /// A prefix path is set but holds no valid prefix.
    Invalid,
    /// A folder verified to hold a Wine prefix (`user.reg` is in it).
    Valid(String),
}

/// `getWinePrefixFolder`: the "real" Wine prefix folder of a game, where `user.reg` is. Only on Linux and only for a
/// named app (D-07), through the context's settings seam: a proton prefix is its `pfx` folder, and a path that is not
/// rooted or holds no `user.reg` is not a valid prefix (`ValidWinePrefix`). A game with no `wineVersion`, or a proton
/// game with no prefix, is an exception in the TS (a game with no `wineVersion` is not: it uses the default Wine).
fn wine_prefix(ctx: &LegendaryCtx, app_name: Option<&str>) -> Result<Prefix, EosError> {
    let Some(app_name) = app_name.filter(|name| !name.is_empty()) else {
        return Ok(Prefix::None);
    };
    if ctx.platform != Platform::Linux {
        return Ok(Prefix::None);
    }
    let settings = ctx
        .game_settings()
        .wine_settings(app_name)
        .ok_or(EosError::SettingsUnavailable)?;
    // A game with no `wineVersion` of its own runs under the default Wine (the TS threw on its `.type`); only a seam that cannot say is
    // unavailable (delta `legendary-eos-missing-wine-version-uses-the-default`).
    let proton = match settings.proton {
        Some(proton) => proton,
        None => ctx
            .game_settings()
            .default_wine_is_proton()
            .ok_or(EosError::SettingsUnavailable)?,
    };
    let prefix_path = match (proton, settings.wine_prefix) {
        (true, Some(prefix)) => join_path(false, &prefix, "pfx"),
        // `join(undefined, 'pfx')` throws.
        (true, None) => return Err(EosError::Failed),
        (false, Some(prefix)) => prefix,
        // `ValidWinePrefix.safeParse(undefined)` fails.
        (false, None) => return Ok(Prefix::Invalid),
    };
    if is_rooted(&prefix_path) && Path::new(&prefix_path).join("user.reg").exists() {
        Ok(Prefix::Valid(prefix_path))
    } else {
        Ok(Prefix::Invalid)
    }
}

/// Whether a declined prefix is reported (D-54): the panel's ops tell the user, a launch does not.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Report {
    /// A fixed warning in the log and a WARNING dialog (through the context's UI, when it has one).
    Notify,
    /// Nothing (the launch's own flow reports; a first launch has no prefix yet).
    Silent,
}

/// The log line of a declined prefix: fixed, it names no path and no app.
const PREFIX_NOT_READY_LOG: &str = "EOS overlay: the game's Wine prefix is not set up yet";

/// A declined prefix is no longer silent: the fixed warning is logged under the Legendary prefix and one WARNING dialog is raised through
/// the UI seam, as the crate's other dialogs are (`failure.rs`). Fixed texts only, no path (T-91.2-09); a context with no UI shows nothing.
fn declined_prefix(ctx: &LegendaryCtx, report: Report) {
    if report == Report::Silent {
        return;
    }
    ctx.log(Level::Warning, PREFIX_NOT_READY_LOG);
    let Some(ui) = ctx.launch.engine.ui.as_deref() else {
        return;
    };
    let catalog = &ctx.launch.engine.i18n;
    let none = Map::<String, Value>::new();
    let title = catalog.t("box.warning.title", "Warning", &none);
    let message = catalog.t(
        "gamelib:box.warning.eosPrefixNotReady",
        "The game's Wine prefix is not set up yet. Run the game once, then try again.",
        &none,
    );
    ui.raise_main_window();
    ui.show_dialog(&title, &message, "WARNING", "");
}

/// `eos-overlay <action>` with `--prefix <prefix>` when the lookup found one.
fn prefixed(action: &str, prefix: &Prefix) -> LegendaryCommand {
    let command = LegendaryCommand::eos_overlay(action);
    match prefix {
        Prefix::Valid(path) => command.text("--prefix", path),
        Prefix::None | Prefix::Invalid => command,
    }
}

/// `enable`: `{ wasEnabled, installNow? }`. An overlay that is not installed answers `installNow: true` (the renderer
/// asks the user, then calls `install`); a prefix that is not valid answers `wasEnabled: false` without a word.
pub async fn enable(
    ctx: &LegendaryCtx,
    host: &RunnerHost,
    app_name: &str,
) -> Result<Value, EosError> {
    enable_reporting(ctx, host, app_name, Report::Notify).await
}

/// [`enable`] with the report a declined prefix gets chosen by the caller (a launch passes [`Report::Silent`]).
pub async fn enable_reporting(
    ctx: &LegendaryCtx,
    host: &RunnerHost,
    app_name: &str,
    report: Report,
) -> Result<Value, EosError> {
    if !is_installed(ctx) {
        return Ok(json!({ "wasEnabled": false, "installNow": true }));
    }
    let prefix = wine_prefix(ctx, Some(app_name))?;
    // Can't enable the overlay if we don't have a valid prefix. The TS carried an unacted note to tell the user; the user is told now
    // (delta `legendary-eos-declined-prefix-is-reported`).
    if prefix == Prefix::Invalid {
        declined_prefix(ctx, report);
        return Ok(json!({ "wasEnabled": false }));
    }
    run_legendary(
        ctx,
        &prefixed("enable", &prefix),
        plain_run(Some("Enabling EOS Overlay")),
        host,
        Arc::new(NullSink),
    )
    .await?;
    Ok(json!({ "wasEnabled": true }))
}

/// `disable`: with no valid prefix there is nothing to disable.
pub async fn disable(
    ctx: &LegendaryCtx,
    host: &RunnerHost,
    app_name: &str,
) -> Result<(), EosError> {
    let prefix = wine_prefix(ctx, Some(app_name))?;
    if prefix == Prefix::Invalid {
        declined_prefix(ctx, Report::Notify);
        return Ok(());
    }
    run_legendary(
        ctx,
        &prefixed("disable", &prefix),
        plain_run(Some("Disabling EOS Overlay")),
        host,
        Arc::new(NullSink),
    )
    .await?;
    Ok(())
}

/// `Overlay enabled: (Yes|No)` at the end of a line (legendary prefixes it with `[cli] INFO: `).
fn enabled_line_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(r"Overlay enabled:[ \t]*(Yes|No)[ \t]*$")
            .unwrap_or_else(|e| panic!("the overlay enabled pattern does not compile: {e}"))
    })
}

/// The most a pipe may hold without a line break before its pending text is dropped: no line of legendary's `info` output is
/// near it, so a pipe that never breaks a line cannot grow the buffer without bound.
const ENABLED_PENDING_CAP: usize = 64 * 1024;

/// The enabled probe's reader (D-54): output is a piece of the pipe, not a line, so each pipe's text is kept until its line break and
/// the answer is read from the whole `Overlay enabled: (Yes|No)` line. A `Yes` on another line of the same chunk (a registry line
/// that says `present: Yes`) no longer answers true, and a line cut across two chunks is still read. It holds no state between runs:
/// every probe makes its own.
#[derive(Debug, Default)]
struct EnabledLines {
    /// The text after the last line break, per pipe (stdout, stderr).
    pending: [String; 2],
    /// What the `Overlay enabled` line said, once it was seen.
    answer: Option<bool>,
}

impl EnabledLines {
    fn slot(pipe: Pipe) -> usize {
        match pipe {
            Pipe::Stdout => 0,
            Pipe::Stderr => 1,
        }
    }

    /// The answer a finished line gives.
    fn read(line: &str) -> Option<bool> {
        enabled_line_re()
            .captures(line.trim_end_matches('\r'))
            .and_then(|c| c.get(1))
            .map(|m| m.as_str() == "Yes")
    }

    /// Feeds one chunk; `Some` the first time a whole `Overlay enabled` line was read (the probe is ended then), `None` otherwise.
    fn feed(&mut self, pipe: Pipe, text: &str) -> Option<bool> {
        if self.answer.is_some() {
            return None;
        }
        let pending = &mut self.pending[Self::slot(pipe)];
        pending.push_str(text);
        while let Some(end) = pending.find('\n') {
            let line: String = pending.drain(..=end).collect();
            if let Some(enabled) = Self::read(line.trim_end_matches('\n')) {
                self.answer = Some(enabled);
                return self.answer;
            }
        }
        if pending.len() > ENABLED_PENDING_CAP {
            pending.clear();
        }
        None
    }

    /// The run ended: a last line with no line break after it is read now. Answers whether the line was seen.
    fn finish(&mut self) -> Option<bool> {
        if self.answer.is_none() {
            self.answer = self.pending.iter().find_map(|line| Self::read(line));
        }
        self.answer
    }
}

/// The enabled probe's output handler: reads the `Overlay enabled` line across chunks ([`EnabledLines`]) and ends the run when it is seen.
struct EnabledProbe {
    ctx: LegendaryCtx,
    lines: Mutex<EnabledLines>,
}

impl EnabledProbe {
    fn new(ctx: &LegendaryCtx) -> EnabledProbe {
        EnabledProbe {
            ctx: ctx.clone(),
            lines: Mutex::new(EnabledLines::default()),
        }
    }

    /// Whether the line said `Yes`; false for `No` and for output with no such line.
    fn enabled(&self) -> bool {
        self.lines
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .finish()
            .unwrap_or(false)
    }
}

impl OutputSink for EnabledProbe {
    fn chunk(&self, pipe: Pipe, text: &str) {
        let decided = self
            .lines
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .feed(pipe, text);
        if decided.is_some() {
            abort_probe(&self.ctx);
        }
    }
}

/// `isEnabled`: whether the overlay is enabled (for one game's prefix on Linux, globally on Windows and macOS).
/// `eos-overlay info` is read until its `Overlay enabled` line and then ended from its handler.
pub async fn is_enabled(
    ctx: &LegendaryCtx,
    host: &RunnerHost,
    app_name: Option<&str>,
) -> Result<bool, EosError> {
    is_enabled_reporting(ctx, host, app_name, Report::Notify).await
}

/// [`is_enabled`] with the report a declined prefix gets chosen by the caller (a launch passes [`Report::Silent`]).
pub async fn is_enabled_reporting(
    ctx: &LegendaryCtx,
    host: &RunnerHost,
    app_name: Option<&str>,
    report: Report,
) -> Result<bool, EosError> {
    let prefix = wine_prefix(ctx, app_name)?;
    if prefix == Prefix::Invalid {
        declined_prefix(ctx, report);
        return Ok(false);
    }
    let probe = Arc::new(EnabledProbe::new(ctx));
    let sink: Arc<dyn OutputSink> = probe.clone();
    run_legendary(
        ctx,
        &prefixed("info", &prefix),
        observed_run("Checking if EOS Overlay is enabled"),
        host,
        sink,
    )
    .await?;
    Ok(probe.enabled())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn eos_not_signed_in_answers_its_own_text_per_op() {
        assert_eq!(
            EosError::NotSignedIn.text("legendary_eos_latest_version"),
            "legendary_eos_latest_version:not-signed-in"
        );
        // Distinct from the empty version and from the generic failure.
        assert_ne!(
            EosError::NotSignedIn.text("op"),
            EosError::Failed.text("op")
        );
    }

    /// Feeds every chunk to a fresh reader; what it decided on, if anything, and the answer after the run ended.
    fn read_chunks(chunks: &[(Pipe, &str)]) -> (Option<bool>, Option<bool>) {
        let mut lines = EnabledLines::default();
        let mut decided = None;
        for (pipe, text) in chunks {
            decided = decided.or(lines.feed(*pipe, text));
        }
        (decided, lines.finish())
    }

    #[test]
    fn eos_enabled_line_cut_across_chunks_is_still_read_and_another_line_s_yes_is_not() {
        // "Overlay ena" + "bled: No\nRegistry key present: Yes": a per-chunk test could read the second chunk's `Yes`.
        let (decided, last) = read_chunks(&[
            (Pipe::Stderr, "[cli] INFO: Overlay ena"),
            (
                Pipe::Stderr,
                "bled: No\n[cli] INFO: Registry key present: Yes\n",
            ),
        ]);
        assert_eq!((decided, last), (Some(false), Some(false)));
        // The same output in one chunk, the `Yes` line first.
        let (decided, last) = read_chunks(&[(
            Pipe::Stderr,
            "[cli] INFO: Registry key HKLM present: Yes\n[cli] INFO: Overlay enabled: No\n",
        )]);
        assert_eq!((decided, last), (Some(false), Some(false)));
        // A value cut in the middle waits for its end.
        let (decided, last) = read_chunks(&[
            (Pipe::Stderr, "[cli] INFO: Overlay enabled: Y"),
            (Pipe::Stderr, "es\n"),
        ]);
        assert_eq!((decided, last), (Some(true), Some(true)));
    }

    #[test]
    fn eos_enabled_line_without_a_line_break_is_read_when_the_run_ends() {
        let (decided, last) = read_chunks(&[(Pipe::Stderr, "[cli] INFO: Overlay enabled: Yes")]);
        assert_eq!((decided, last), (None, Some(true)));
        // Output with no such line answers nothing, so the probe reads false.
        let (decided, last) = read_chunks(&[(Pipe::Stdout, "[cli] INFO: Overlay information:\n")]);
        assert_eq!((decided, last), (None, None));
    }

    #[test]
    fn eos_enabled_reader_keeps_each_pipe_apart_and_holds_no_state_between_runs() {
        // Half a line on each pipe never joins into one.
        let (decided, _) =
            read_chunks(&[(Pipe::Stdout, "Overlay enabled: "), (Pipe::Stderr, "Yes\n")]);
        assert_eq!(decided, None);
        // A second reader over the same output answers what the first did (the probe-edge idempotency check).
        let chunks = [(Pipe::Stderr, "[cli] INFO: Overlay enabled: Yes\n")];
        assert_eq!(read_chunks(&chunks), read_chunks(&chunks));
    }
}
