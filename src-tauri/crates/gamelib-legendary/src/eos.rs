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
//! - a declined prefix is silent (no log, no run), and the TS `FIXME` to tell the user is not acted on;
//! - the probe's size in bytes and the install run's own MiB figure share one `current_download_size`;
//! - the enabled probe is a per-chunk substring test, so a `Yes` on another line of the same chunk answers true;
//! - a cancelled or failed install still ends `done`;
//! - a game whose settings have no `wineVersion` makes the Linux prefix lookup throw (`<op>:failed`).

use std::sync::{Arc, Mutex, OnceLock};

use gamelib_core::process::Pipe;
use gamelib_launch::runner::call_runner::RunnerHost;
use gamelib_launch::runner::stream::OutputSink;
use gamelib_log::Level;
use regex::Regex;
use serde_json::{json, Map, Value};

use crate::command::LegendaryCommand;
use crate::ctx::LegendaryCtx;
use crate::disk::{is_str, member, read_json};
use crate::game::send_game_status;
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
}

impl EosError {
    /// The text the op answers with.
    pub fn text(&self, op: &str) -> String {
        match self {
            EosError::Failed => format!("{op}:failed"),
            EosError::SettingsUnavailable => format!("{op}:settings-unavailable"),
            EosError::Run(text) => text.clone(),
        }
    }
}

impl From<RunError> for EosError {
    fn from(error: RunError) -> EosError {
        EosError::Run(error.text().to_string())
    }
}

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

/// The options of a run under the overlay's abort id that an output handler watches (and may end).
fn observed_run(log_message_prefix: &str) -> RunOptions {
    RunOptions {
        abort_id: Some(EOS_OVERLAY_APP_NAME.to_string()),
        log_message_prefix: Some(log_message_prefix.to_string()),
        log_targets: Vec::new(),
        observe: true,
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
}

impl SizeProbe {
    fn new(ctx: &LegendaryCtx) -> SizeProbe {
        SizeProbe {
            ctx: ctx.clone(),
            bytes: Mutex::new(0.0),
        }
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
        abort_probe(&self.ctx);
    }
}

/// `install`: the renderer is told `installing` (`updating` when the overlay is installed), the size probe runs and is
/// ended from its handler, the size is set on the overlay's progress state, the `-y` install runs through the
/// progress sink, and the renderer is told `done` whatever happened. Answers the install run's error text, if any.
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
    run_legendary(
        ctx,
        &LegendaryCommand::eos_overlay("install").text("--path", &path),
        observed_run("Getting EOS Overlay install size"),
        host,
        probe_sink,
    )
    .await?;
    let download_size = probe.bytes();

    // The EOS Overlay doesn't support Ctrl-C-pausing, so it's fine to just do this.
    ctx.progress()
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .entry(EOS_OVERLAY_APP_NAME.to_string())
        .or_default()
        .set_current_download_size(download_size);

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

    send_game_status(ctx, EOS_OVERLAY_APP_NAME, "done");
    Ok(res.error)
}
