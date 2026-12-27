//! The per-game flows of `LegendaryGame` (games.ts) ported to Rust crate ops, one module each: `install` (and the
//! EA and Ubisoft installers) and `update` in 91-14, `repair`, `uninstall` (and force-uninstall), `import`,
//! `sync_saves` and `egl_sync` in 91-15, `move_install` in 91-16, `save_path` (the default save path) in 91.2-07. This module holds what they share:
//! the game's facts as the TS `getGameInfo()` hands them out, the global settings a download reads, and the per-game
//! log writer a legendary run is given.
//!
//! Every flow answers a [`Status`] (the TS `{ status, error? }`) or an `Err(text)` where the TS rejected: the text is
//! the op's fixed failure, or the TS thrown message where the golden pins one (`get_install_info`).

pub mod egl_sync;
pub mod import;
pub mod install;
pub mod move_install;
pub mod repair;
pub mod save_path;
#[cfg(windows)]
pub(crate) mod signature;
pub mod sync_saves;
pub mod uninstall;
pub mod update;

use gamelib_core::helper_output::FailCause;
use gamelib_launch::runner::call_runner::ExecResult;
use gamelib_launch::runner::stream::LogHandOff;
use gamelib_log::frame::FrameTarget;
use gamelib_log::Level;
use serde_json::{json, Map, Value};

use crate::ctx::LegendaryCtx;
use crate::disk::{is_truthy, opt_member, Thrown};
use crate::library;

/// The error of an install or update that legendary reported as failed and still ended with exit 0.
pub(crate) const REPORTED_FAILURE: &str = "legendary reported a failed download";

/// What a flow resolves to: the TS `{ status: 'done' | 'error' | 'abort', error?: string }`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Status {
    pub status: &'static str,
    pub error: Option<String>,
    /// Why a failed download failed, where GameLib knows.
    pub cause: Option<FailCause>,
    /// A done run that nothing legendary printed confirms.
    pub unconfirmed: bool,
}

impl Status {
    pub fn done() -> Status {
        Status {
            status: "done",
            error: None,
            cause: None,
            unconfirmed: false,
        }
    }

    pub fn abort() -> Status {
        Status {
            status: "abort",
            error: None,
            cause: None,
            unconfirmed: false,
        }
    }

    pub fn error(error: Option<String>) -> Status {
        Status {
            status: "error",
            error,
            cause: None,
            unconfirmed: false,
        }
    }

    pub fn with_cause(mut self, cause: Option<FailCause>) -> Status {
        self.cause = cause;
        self
    }

    /// The object the op answers: `error` is absent unless the TS set it, `cause` unless a failure has one,
    /// `unconfirmed` only when it is true.
    pub fn to_value(&self) -> Value {
        let mut out = Map::new();
        out.insert("status".into(), Value::from(self.status));
        if let Some(error) = &self.error {
            out.insert("error".into(), Value::from(error.clone()));
        }
        if let Some(cause) = self.cause {
            out.insert("cause".into(), Value::from(cause.as_str()));
        }
        if self.unconfirmed {
            out.insert("unconfirmed".into(), Value::from(true));
        }
        Value::Object(out)
    }
}

/// The facts of one title a flow reads from `getGameInfo()`.
#[derive(Debug, Clone, PartialEq)]
pub struct GameView {
    pub app_name: String,
    /// The title as a JS template literal prints it.
    pub title: String,
    /// `thirdPartyManagedApp`, when truthy: the launcher that owns the title.
    pub third_party: Option<String>,
    pub is_ea_managed: bool,
    pub is_ubisoft_managed: bool,
    /// `install.platform`: where the title is installed. `None` for a title that is not.
    pub install_platform: Option<String>,
    /// `install.install_path`: where the title is installed (the TS `if (!install_path)` reads an absent or empty one
    /// as none).
    pub install_path: Option<String>,
}

/// `LegendaryGame.getGameInfo()`: the library entry, or, for a title that is not in the library, the TS's empty
/// fallback after its error line. `Err` is a metadata file the TS threw on.
pub fn game_view(ctx: &LegendaryCtx, app_name: &str) -> Result<GameView, Thrown> {
    let Some(info) = library::game_info(ctx, app_name, false)? else {
        ctx.log(
            Level::Error,
            &format!(
                "Could not get game info for {app_name}, returning empty object. Something is probably gonna go wrong soon"
            ),
        );
        return Ok(GameView {
            app_name: String::new(),
            title: String::new(),
            third_party: None,
            is_ea_managed: false,
            is_ubisoft_managed: false,
            install_platform: None,
            install_path: None,
        });
    };
    let flag = |key: &str| is_truthy(opt_member(Some(&info), key));
    let third_party = match opt_member(Some(&info), "thirdPartyManagedApp") {
        Some(value) if is_truthy(Some(value)) => Some(match value.as_str() {
            Some(text) => text.to_string(),
            None => value.to_value().to_string(),
        }),
        _ => None,
    };
    Ok(GameView {
        app_name: opt_member(Some(&info), "app_name")
            .and_then(|v| v.as_str())
            .unwrap_or_default()
            .to_string(),
        title: match opt_member(Some(&info), "title") {
            Some(title) => match title.as_str() {
                Some(text) => text.to_string(),
                None => title.to_value().to_string(),
            },
            None => "undefined".to_string(),
        },
        third_party,
        is_ea_managed: flag("isEAManaged"),
        is_ubisoft_managed: flag("isUbisoftManaged"),
        install_platform: opt_member(opt_member(Some(&info), "install"), "platform")
            .and_then(|v| v.as_str())
            .map(str::to_string),
        install_path: opt_member(opt_member(Some(&info), "install"), "install_path")
            .and_then(|v| v.as_str())
            .map(str::to_string),
    })
}

/// JS truthiness of a settings value.
fn truthy(value: Option<&Value>) -> bool {
    match value {
        None | Some(Value::Null) => false,
        Some(Value::Bool(b)) => *b,
        Some(Value::Number(n)) => n.as_f64().is_some_and(|n| n != 0.0 && !n.is_nan()),
        Some(Value::String(s)) => !s.is_empty(),
        Some(Value::Array(_) | Value::Object(_)) => true,
    }
}

/// What a download reads from the global settings (`config.getSettings()`).
#[derive(Debug, Clone, PartialEq)]
pub struct RunSettings {
    /// `maxWorkers`, when set: a positive integer (the TS `PositiveInteger.parse`).
    pub max_workers: Option<f64>,
    pub download_no_https: bool,
    pub disable_logs: bool,
}

/// Reads the three settings. `Err` is a `maxWorkers` the TS `PositiveInteger.parse` throws on (set, but not a
/// positive integer).
pub fn run_settings(ctx: &LegendaryCtx) -> Result<RunSettings, Thrown> {
    let settings = gamelib_engine::config::global_settings(&ctx.launch.engine);
    let max_workers = match settings.get("maxWorkers") {
        value if truthy(value) => match value.and_then(Value::as_f64) {
            Some(n) if n.fract() == 0.0 && n > 0.0 => Some(n),
            _ => return Err(Thrown),
        },
        _ => None,
    };
    Ok(RunSettings {
        max_workers,
        download_no_https: truthy(settings.get("downloadNoHttps")),
        disable_logs: truthy(settings.get("disableLogs")),
    })
}

/// `createGameLogWriter(app, 'legendary', kind, { disableLogs, verboseLogs: false })` as the runner is handed it:
/// the typed target and the writer's switch (`verboseLogs` only matters for the launch log). `rotate` is whether the
/// writer still owes its rotation: the first run of a flow, never a retry that reuses the writer.
pub fn log_writer(app_name: &str, kind: &str, disabled: bool, rotate: bool) -> LogHandOff {
    LogHandOff {
        target: FrameTarget {
            kind: "game".to_string(),
            app_name: Some(app_name.to_string()),
            runner: Some("legendary".to_string()),
            log_type: Some(kind.to_string()),
        },
        disabled,
        rotate: rotate && !disabled,
    }
}

/// `info.manifest?.download_size` in bytes, NaN when the install info has none (the TS passed `undefined`, which
/// makes every percent NaN, so the parser never emits).
pub fn manifest_download_size(info: &gamelib_store::json::Json) -> f64 {
    opt_member(opt_member(Some(info), "manifest"), "download_size")
        .and_then(gamelib_store::json::Json::as_f64)
        .unwrap_or(f64::NAN)
}

/// `sendGameStatusUpdate`: the renderer's `gameStatusUpdate`. The TS also emitted it on the backend bus, which nothing
/// but a test listens to (`golden/flows/deltas.json`, `legendary-bus-events-are-observer-calls`).
pub fn send_game_status(ctx: &LegendaryCtx, app_name: &str, status: &str) {
    ctx.launch.engine.emitter.emit(
        "gameStatusUpdate",
        vec![json!({ "appName": app_name, "runner": "legendary", "status": status })],
    );
}

/// The `ExecResult` the TS flows answered, as the op answers it: `{ stdout, stderr }` and `error` or `abort` when
/// set. The runner's `fullCommand` is left out (the TS result of these flows carried neither it nor a path).
pub fn exec_value(res: &ExecResult) -> Value {
    let mut out = Map::new();
    out.insert("stdout".into(), Value::from(res.stdout.clone()));
    out.insert("stderr".into(), Value::from(res.stderr.clone()));
    if let Some(error) = &res.error {
        out.insert("error".into(), Value::from(error.clone()));
    }
    if let Some(abort) = res.abort {
        out.insert("abort".into(), Value::from(abort));
    }
    Value::Object(out)
}

/// `{ stdout: '', stderr: '' }`: the answer of a flow that ran nothing.
pub fn empty_exec() -> ExecResult {
    ExecResult {
        stdout: String::new(),
        stderr: String::new(),
        full_command: String::new(),
        error: None,
        abort: None,
    }
}

/// `config.getSettings().disableLogs`, for the flows that read no other setting.
pub fn disable_logs(ctx: &LegendaryCtx) -> bool {
    let settings = gamelib_engine::config::global_settings(&ctx.launch.engine);
    truthy(settings.get("disableLogs"))
}

/// `text` with each of `paths` (the folder or prefix the caller named) replaced by `<path>`, for a log line: the
/// runner's own output can name the path the caller gave it, and a `gamelib.log` line names no path (Prohibition 1).
/// The answer to the caller keeps the original text.
pub fn scrub(text: &str, paths: &[&str]) -> String {
    let mut out = text.to_string();
    for path in paths.iter().filter(|p| !p.is_empty()) {
        out = out.replace(path, "<path>");
    }
    out
}

/// Whether `path` is absolute in the sense of the TS `Path` schema (`path.parse(p).root` is set).
pub fn is_rooted(path: &str) -> bool {
    std::path::Path::new(path)
        .components()
        .next()
        .is_some_and(|c| {
            matches!(
                c,
                std::path::Component::RootDir | std::path::Component::Prefix(_)
            )
        })
}
