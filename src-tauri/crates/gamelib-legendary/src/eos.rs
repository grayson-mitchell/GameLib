//! The EOS overlay operations of `eos_overlay/eos_overlay.ts`, as crate ops (Phase 91, D-06, D-13): `getStatus`,
//! `getLatestVersion`, `updateInfo`, `install`, `remove`, `enable`, `disable` and `isEnabled`, each equal to the TS on
//! macOS, Windows and Linux for every recorded `golden/eos` case.
//!
//! The overlay is legendary's own `eos-overlay` subcommand run under one fixed abort id, the overlay's app name.
//! Two of its runs are probes that end themselves from inside the output handler, exactly as the TS did:
//!
//! - the install size probe (`eos-overlay install --path <default>`, no `-y`) is ended on the first `Download size:`
//!   line, and the size in bytes becomes the overlay's `current_download_size` in the per-app progress state;
//! - the enabled probe (`eos-overlay info`) is ended on the chunk that holds `Overlay enabled`, and the answer is
//!   whether that chunk holds `Yes`.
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
//! Quirks copied as the TypeScript has them (91-10 "D-20 candidates"; todos in `.planning/todos/pending`):
//! - a declined prefix is silent (no log, no run), and the TS carries an unacted note to tell the user;
//! - the enabled probe is a per-chunk substring test, so a `Yes` on another line of the same chunk answers true;
//! - a game whose settings have no `wineVersion` makes the Linux prefix lookup throw (`<op>:failed`).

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
use crate::parse::js;
use crate::parse::progress::Action;
use crate::progress_sink::ProgressSink;
use crate::runner::{run_legendary, RunError, RunOptions};

/// `eosOverlayAppName`: the abort id of every overlay run and the app the overlay's progress is kept under.
pub const EOS_OVERLAY_APP_NAME: &str = "98bc04bc842e4906993fd6d6644ffb8d";

/// Why an overlay operation did not answer the way the TS did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EosError {
    /// An exception the TS let escape (an unreadable or malformed state file, a game with no `wineVersion`).
    Failed,
    /// A Linux prefix lookup with no settings seam filled in (the shell fills it in 91.1).
    SettingsUnavailable,
    /// A run that could not start; the text is the runner's fixed one, never a path.
    Run(String),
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
            EosError::Run(text) => text.clone(),
            EosError::NotSignedIn => format!("{op}:not-signed-in"),
        }
    }
}

impl From<RunError> for EosError {
    fn from(error: RunError) -> EosError {
        EosError::Run(error.text().to_string())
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
        ..Default::default()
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
        observed_run("Getting EOS Overlay install size"),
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
    let sink: Arc<dyn OutputSink> = Arc::new(ProgressSink::new(
        ctx,
        EOS_OVERLAY_APP_NAME,
        Action::Installing,
        download_size,
    ));
    let res = run_legendary(
        ctx,
        &LegendaryCommand::eos_overlay("install")
            .flag("-y")
            .text("--path", &path),
        observed_run("Installing EOS Overlay"),
        host,
        sink,
    )
    .await?;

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
/// truthiness, and anything else (a string, a number, an object, nothing) is a warning and no run.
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
    run_legendary(
        ctx,
        &LegendaryCommand::eos_overlay("remove").flag("-y"),
        plain_run(None),
        host,
        Arc::new(NullSink),
    )
    .await?;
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
/// game with no prefix, is an exception in the TS.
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
    let proton = settings.proton.ok_or(EosError::Failed)?;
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
    if !is_installed(ctx) {
        return Ok(json!({ "wasEnabled": false, "installNow": true }));
    }
    let prefix = wine_prefix(ctx, Some(app_name))?;
    // Can't enable the overlay if we don't have a valid prefix. The TS carries an unacted note to tell the user;
    // todo 2026-12-02-legendary-eos-declined-prefix-is-silent-and-a-game-without-a-wine-version-throws records it.
    if prefix == Prefix::Invalid {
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

/// The enabled probe's output handler: the chunk that holds `Overlay enabled` decides (whether that chunk holds
/// `Yes`) and ends the run. A chunk is a piece of the pipe, not a line, so another line of the same chunk can say
/// `Yes` (a copied quirk).
struct EnabledProbe {
    ctx: LegendaryCtx,
    enabled: AtomicBool,
}

impl OutputSink for EnabledProbe {
    fn chunk(&self, _pipe: Pipe, text: &str) {
        if text.contains("Overlay enabled") {
            self.enabled.store(text.contains("Yes"), Ordering::SeqCst);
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
    let prefix = wine_prefix(ctx, app_name)?;
    if prefix == Prefix::Invalid {
        return Ok(false);
    }
    let probe = Arc::new(EnabledProbe {
        ctx: ctx.clone(),
        enabled: AtomicBool::new(false),
    });
    let sink: Arc<dyn OutputSink> = probe.clone();
    run_legendary(
        ctx,
        &prefixed("info", &prefix),
        observed_run("Checking if EOS Overlay is enabled"),
        host,
        sink,
    )
    .await?;
    Ok(probe.enabled.load(Ordering::SeqCst))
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
}
