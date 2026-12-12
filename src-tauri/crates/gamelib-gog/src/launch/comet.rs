//! Comet, GOG's Galaxy helper, beside a launch (`games.ts:941-1014`, D-17, D-07). Comet runs for the length of the game's run
//! so the game's Galaxy features (achievements, overlay, friends) work, and is stopped when the run settles.
//!
//! **The process.** Comet is a `SpawnClass::Helper` through the runner seam (`ctx.runner()`, abort id [`COMET_ABORT_ID`], no
//! `log_targets`): it dies with GameLib, never outlives it. It is polled beside the game's run in the launch's own future (no
//! detached task, Decision 2), and holds a `gog-comet` [`gamelib_core::shutdown::Registrant`] for exactly as long as it is in
//! flight. It is stopped by [`Comet::stop`] (`abort_run`, awaited within [`COMET_STOP_BOUND`]) when the game's run settles,
//! and when the shutdown token fires.
//!
//! **Skip rules**, in the TS order: no stored username; `experimentalFeatures.cometSupport === false`; credentials that are
//! missing, or lack the access token, refresh token or user id (a Warning under `Gog`, and the game still launches).
//!
//! **Tokens** are on comet's argv (`--access-token`, `--refresh-token`: both are `SENSITIVE_FLAGS`, so the runner's own log
//! line redacts them) and comet's output is untrusted and may echo them: [`CometSink`] replaces both with `<redacted>` before
//! a line reaches the `comet` runner log (T-92-131). No token is in a log line or an answer here.

use std::future::Future;
use std::pin::Pin;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use gamelib_core::process::Pipe;
use gamelib_core::shutdown::Registrant;
use gamelib_engine::config::{global_settings_merged, SettingsFacts};
use gamelib_engine::jsutil::js_truthy;
use gamelib_launch::runner::call_runner::{
    EnvList, ExecResult, RunnerCallArgs, RunnerHost, RunnerProps, SpawnClassArg,
};
use gamelib_launch::runner::stream::{LaunchLogSink, OutputSink};
use gamelib_launch::runner::RunnerName;
use gamelib_log::frame::{target_of, FrameTarget};
use gamelib_log::{Entry, Level, Prefix, TargetBatch};
use serde_json::Value;

use crate::auth::credentials;
use crate::auth::user::stored_user_data;
use crate::ctx::GogCtx;
use crate::runner::resolve_comet_bin;

/// The id comet runs under: the abort table, the shutdown registrant and the TS `LongLivedHandle` all name it.
pub const COMET_ABORT_ID: &str = "gog-comet";

/// The longest [`Comet::stop`] waits for comet to answer after it was told to end (D-17).
pub const COMET_STOP_BOUND: Duration = Duration::from_secs(2);

const REDACTED: &str = "<redacted>";

fn log_gog(ctx: &GogCtx, level: Level, text: &str) {
    ctx.launch.log_sink.general(Prefix::Gog, level, text);
}

/// `secret` split and joined: tokens can contain regex metacharacters, so no pattern is built from them.
pub fn redact_secrets(text: &str, secrets: &[String]) -> String {
    let mut out = text.to_string();
    for secret in secrets {
        if !secret.is_empty() {
            out = out
                .split(secret.as_str())
                .collect::<Vec<_>>()
                .join(REDACTED);
        }
    }
    out
}

/// What comet's output goes through on its way to the `comet` runner log (`getRunnerLogWriter('comet', { disableLogs })`):
/// the secrets are replaced, and a disabled log (the global `disableLogs`) sends nothing. The first write carries the
/// log's rotation.
pub struct CometSink {
    log: Arc<dyn LaunchLogSink>,
    secrets: Vec<String>,
    disabled: bool,
    first: Mutex<bool>,
}

impl CometSink {
    pub fn new(log: Arc<dyn LaunchLogSink>, secrets: Vec<String>, disabled: bool) -> CometSink {
        CometSink {
            log,
            secrets,
            disabled,
            first: Mutex::new(true),
        }
    }

    /// `logWriter.writeString(text)` on the comet runner log.
    fn write(&self, text: &str) {
        if self.disabled || text.is_empty() {
            return;
        }
        let Ok(target) = target_of(FrameTarget {
            kind: "runner".to_string(),
            app_name: None,
            runner: Some("comet".to_string()),
            log_type: None,
        }) else {
            return;
        };
        let rotate = std::mem::take(&mut *self.first.lock().unwrap_or_else(|e| e.into_inner()));
        self.log.submit(vec![TargetBatch {
            target,
            rotate,
            entries: vec![Entry::Raw(text.to_string())],
        }]);
    }

    /// Writes what the sink still holds. Called once, when comet has stopped.
    pub fn flush(&self) {}
}

impl OutputSink for CometSink {
    fn chunk(&self, _pipe: Pipe, text: &str) {
        self.write(&redact_secrets(text, &self.secrets));
    }
}

/// Why comet is not started for this launch.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Skip {
    /// No stored user, or one with no username.
    NoUser,
    /// `experimentalFeatures.cometSupport === false`.
    SupportOff,
    /// The credentials are unavailable (offline or signed out) or incomplete: the game still launches.
    NoCredentials,
}

/// The skip rules before the credentials are fetched (`games.ts:956-961`): the stored username, which is also comet's
/// `--username`, or why comet is skipped.
fn username_or_skip(ctx: &GogCtx) -> Result<String, Skip> {
    let username = stored_user_data(ctx)
        .and_then(|user| user.get("username").cloned())
        .filter(js_truthy)
        .and_then(|name| name.as_str().map(str::to_string));
    let Some(username) = username else {
        return Err(Skip::NoUser);
    };
    let settings = global_settings_merged(&ctx.launch.engine, &SettingsFacts::default());
    let support = settings
        .get("experimentalFeatures")
        .and_then(|features| features.get("cometSupport"));
    if support == Some(&Value::Bool(false)) {
        return Err(Skip::SupportOff);
    }
    Ok(username)
}

/// Comet while it runs. Dropping it without [`Comet::stop`] leaves the run to the runner's own drop handling.
pub struct Comet<'a> {
    ctx: &'a GogCtx,
    sink: Arc<CometSink>,
    run: Pin<Box<dyn Future<Output = ExecResult> + Send + 'a>>,
    finished: bool,
    _registrant: Registrant,
}

/// Starts comet when the launch's rules allow it, and logs `Launching Comet!`. `None` is a skip (the game still launches).
pub async fn start<'a>(ctx: &'a GogCtx, host: &'a RunnerHost) -> Option<Comet<'a>> {
    let username = username_or_skip(ctx).ok()?;
    // quick 261110-vdk: `--from-heroic` hard-codes Heroic's config dir, so comet runs in token mode from the credentials
    // GameLib already holds.
    let credentials = credentials::get(ctx, host).await;
    let complete = credentials.as_ref().and_then(|c| {
        Some((
            c.access_token().filter(|t| !t.is_empty())?.to_string(),
            c.refresh_token().filter(|t| !t.is_empty())?.to_string(),
            c.user_id().filter(|t| !t.is_empty())?.to_string(),
        ))
    });
    let Some((access, refresh, user_id)) = complete else {
        log_gog(
            ctx,
            Level::Warning,
            "Comet not started: GOG credentials unavailable (offline or signed out); Galaxy features disabled for this session",
        );
        return None;
    };
    let Ok((dir, bin)) = resolve_comet_bin(ctx) else {
        log_gog(
            ctx,
            Level::Warning,
            "Comet not started: the comet binary could not be found",
        );
        return None;
    };
    let settings = global_settings_merged(&ctx.launch.engine, &SettingsFacts::default());
    let disabled = settings.get("disableLogs").is_some_and(js_truthy);
    let sink = Arc::new(CometSink::new(
        ctx.launch.log_sink.clone(),
        vec![access.clone(), refresh.clone()],
        disabled,
    ));
    let args = RunnerCallArgs {
        stream_id: String::new(),
        command_parts: vec![
            "--access-token".to_string(),
            access,
            "--refresh-token".to_string(),
            refresh,
            "--user-id".to_string(),
            user_id,
            "--username".to_string(),
            username,
            "--quit".to_string(),
        ],
        runner: RunnerProps {
            name: RunnerName::Gog,
            bin,
            dir,
            log_prefix: "Gog".to_string(),
        },
        env: EnvList(Vec::new()),
        wrappers: Vec::new(),
        log_message_prefix: None,
        log_targets: Vec::new(),
        log_sanitizer: None,
        abort_id: Some(COMET_ABORT_ID.to_string()),
        track_key: None,
        cwd: None,
        skip_error_handler: true,
        observe: true,
        spawn_class: SpawnClassArg::Helper,
    };
    let registrant = ctx.shutdown().register(COMET_ABORT_ID);
    let mut run: Pin<Box<dyn Future<Output = ExecResult> + Send + 'a>> =
        Box::pin(ctx.runner().run(args, host, sink.clone()));
    // One poll starts the run (the spawn, and whatever it printed at once); the launch's own run is polled after it.
    let finished = tokio::select! {
        biased;
        _ = &mut run => true,
        _ = std::future::ready(()) => false,
    };
    log_gog(ctx, Level::Info, "Launching Comet!");
    Some(Comet {
        ctx,
        sink,
        run,
        finished,
        _registrant: registrant,
    })
}

impl<'a> Comet<'a> {
    /// Runs `game` to its end with comet beside it. Comet that ends by itself (its `--quit`) is not started again; a
    /// shutdown that begins while the game runs ends comet, never the game.
    pub async fn alongside<T>(&mut self, game: impl Future<Output = T>) -> T {
        tokio::pin!(game);
        let token = self.ctx.shutdown().token();
        let mut told = false;
        loop {
            tokio::select! {
                biased;
                out = &mut game => return out,
                _ = &mut self.run, if !self.finished => self.finished = true,
                _ = token.cancelled(), if !told => {
                    told = true;
                    self.ctx.runner().abort_run(&self.ctx.launch, COMET_ABORT_ID);
                }
            }
        }
    }

    /// `Killing Comet!`, then the end of the run: told through the abort table and awaited within [`COMET_STOP_BOUND`].
    pub async fn stop(mut self) {
        log_gog(self.ctx, Level::Info, "Killing Comet!");
        if !self.finished {
            self.ctx
                .runner()
                .abort_run(&self.ctx.launch, COMET_ABORT_ID);
            let _ = tokio::time::timeout(COMET_STOP_BOUND, &mut self.run).await;
        }
        self.sink.flush();
    }
}
