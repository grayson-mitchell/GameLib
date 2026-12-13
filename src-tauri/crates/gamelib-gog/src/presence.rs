//! GOG presence (`gog/presence.ts`, `gogRuntime.ts`'s `createGogPresence`, and the boot's presence block) in Rust under the
//! shutdown contract (92-20, D-08, D-17): the set and delete of `presence.gog.com/users/<id>/status`, the five-minute keep-alive,
//! the launch hooks' game, the settings listener and the quit-time delete.
//!
//! **Keep-alive (Decision 1).** The first [`set_presence`] that passes its guards arms one task: `interval_at(now + 300 s, 300 s)`
//! with `MissedTickBehavior::Delay`, a `biased` select on a per-arm child of the shutdown token, so the exit stops it and a
//! delete stops it (`clearKeepAlive`, D-DRS-01: unconditional, ahead of every guard). A tick is a set that arms nothing: it holds a
//! `gog-presence` [`Registrant`] only while its POST runs and is dropped, with the request, when the token fires, so a drain after
//! the token names nothing. A tick whose guards fail posts nothing and does not stop the task (the TS interval kept running).
//!
//! **Quit (Decision 2).** [`quit_drain`] is the delete the shell runs as an exit drain: under `timeout(bound)`, not raced against the
//! token (it is exit work, the token has already fired), abandoned not joined, and answers `true` when it overran.
//!
//! **Online (Decision 3).** The TS `runOnceWhenOnline(setPresence)` of the boot becomes an owed flag here: [`set_when_online`] posts
//! at once when online and otherwise owes it, and [`on_online`] (called at the online transition) pays what is owed.
//!
//! **Secrets (T-92-104).** The token and the user id live in the request the builder makes and nowhere else; a failure logs the
//! lead text and axios's category (`Request failed with status code 500`, `Network Error`), never a host, a port, a URL or a body.
//!
//! To add an op, put its name in `cli_only_ops` (and in `runner_host_ops` when its arguments end in the runner host),
//! each list sorted and `gog_`-prefixed, and add its `"gog_..." => {` arm to [`route`]. In 92 every op here is CLI-only (D-20).
//!
//! [`Registrant`]: gamelib_core::shutdown::Registrant

use std::sync::{Mutex, MutexGuard};
use std::time::Duration;

use gamelib_launch::runner::call_runner::RunnerHost;
use gamelib_log::{Level, Prefix};
use serde_json::Value;
use tokio::time::{interval_at, timeout, Instant, MissedTickBehavior};
use tokio_util::sync::CancellationToken;

use crate::auth::{credentials, user};
use crate::ctx::GogCtx;
use crate::http::{presence_delete_request, presence_post_request, send, Accept, PresencePayload};
use crate::library::reads::is_plain_app_name;
use crate::{achievements, decode, playtime, OpSlice, RouteFuture};

pub const SLICE: OpSlice = OpSlice {
    module: "presence",
    ops: &[
        "gog_achievements",
        "gog_achievements_clear",
        "gog_playtime_get",
        "gog_presence_setting_changed",
    ],
    cli_only_ops: &[
        "gog_playtime_drain",
        "gog_playtime_update",
        "gog_presence_delete",
        "gog_presence_set",
    ],
    runner_host_ops: &[
        "gog_achievements",
        "gog_playtime_drain",
        "gog_playtime_get",
        "gog_playtime_update",
        "gog_presence_delete",
        "gog_presence_set",
        "gog_presence_setting_changed",
    ],
    route,
};

/// `GOG_PRESENCE_INTERVAL_MS`: the keep-alive's period, and its first tick's delay.
pub const KEEP_ALIVE_PERIOD: Duration = Duration::from_secs(300);

/// The registrant a keep-alive tick holds while its POST runs.
pub const REGISTRANT: &str = "gog-presence";

/// What the boot owes the online transition: each is a TS `runOnceWhenOnline` callback that found the app offline.
#[derive(Debug, Default, Clone, Copy)]
struct Owed {
    presence: bool,
    playtime_drain: bool,
}

#[derive(Debug, Default)]
struct Inner {
    /// `gogRuntime.presence.getCurrentGame()`: `""` when no game runs.
    current_game: String,
    /// The armed keep-alive's token (a child of the shutdown token); `None` when nothing is armed.
    keep_alive: Option<CancellationToken>,
    owed: Owed,
}

/// The presence and playtime session state, shared by every clone of the [`GogCtx`] (one per boot): the current game, the armed
/// keep-alive and what the boot owes the online transition.
#[derive(Debug, Default)]
pub struct PresenceState {
    inner: Mutex<Inner>,
}

impl PresenceState {
    fn lock(&self) -> MutexGuard<'_, Inner> {
        self.inner.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// `getCurrentGame()`.
    pub fn current_game(&self) -> String {
        self.lock().current_game.clone()
    }

    /// `setCurrentGame(game)`.
    pub fn set_current_game(&self, game: &str) {
        self.lock().current_game = game.to_string();
    }

    /// Whether a keep-alive is armed and still running (the oracle's `keepAlivePending` is 1).
    pub fn keep_alive_armed(&self) -> bool {
        self.lock()
            .keep_alive
            .as_ref()
            .is_some_and(|token| !token.is_cancelled())
    }

    /// `clearKeepAlive()`: stops the armed task, if any, so a later set arms a new one.
    fn clear_keep_alive(&self) {
        if let Some(token) = self.lock().keep_alive.take() {
            token.cancel();
        }
    }

    /// The owed presence set, taken (and cleared).
    fn take_owed_presence(&self) -> bool {
        std::mem::take(&mut self.lock().owed.presence)
    }

    fn owe_presence(&self) {
        self.lock().owed.presence = true;
    }

    /// Whether a presence set is owed to the online transition (for a test to read).
    pub fn presence_owed(&self) -> bool {
        self.lock().owed.presence
    }

    /// A playtime drain is owed to the online transition (`runOnceWhenOnline(syncQueuedPlaytime)`).
    pub(crate) fn owe_playtime_drain(&self) {
        self.lock().owed.playtime_drain = true;
    }

    fn take_owed_playtime_drain(&self) -> bool {
        std::mem::take(&mut self.lock().owed.playtime_drain)
    }

    /// Whether a playtime drain is owed to the online transition (for a test to read).
    pub fn playtime_drain_owed(&self) -> bool {
        self.lock().owed.playtime_drain
    }
}

fn log(ctx: &GogCtx, level: Level, message: &str) {
    ctx.launch.log_sink.general(Prefix::Gog, level, message);
}

/// JavaScript truthiness of a settings value.
fn truthy(value: Option<&Value>) -> bool {
    match value {
        None | Some(Value::Null) => false,
        Some(Value::Bool(b)) => *b,
        Some(Value::Number(n)) => n.as_f64().is_some_and(|f| f != 0.0 && !f.is_nan()),
        Some(Value::String(text)) => !text.is_empty(),
        Some(_) => true,
    }
}

/// `(disablePlaytimeSync, disableGOGPresence)` from the global settings.
pub(crate) fn settings_flags(ctx: &GogCtx) -> (bool, bool) {
    let settings = gamelib_engine::config::global_settings(&ctx.launch.engine);
    (
        truthy(settings.get("disablePlaytimeSync")),
        truthy(settings.get("disableGOGPresence")),
    )
}

/// Who is posting a status: an op (which arms the keep-alive) or a keep-alive tick (which holds the registrant for its POST).
#[derive(Clone, Copy, PartialEq, Eq)]
enum Caller {
    Op,
    Tick,
}

/// `setPresence`: the guards (`disableGOGPresence`, `disablePlaytimeSync`, signed out, offline), the credentials, the arm of the
/// keep-alive (an op only) and the POST. Every failure is a logged line; nothing is returned.
async fn post_status(ctx: &GogCtx, host: &RunnerHost, caller: Caller) {
    let (disable_playtime_sync, disable_presence) = settings_flags(ctx);
    if disable_presence
        || disable_playtime_sync
        || !user::is_logged_in(ctx)
        || !ctx.launch.engine.is_online()
    {
        return;
    }
    let Some(credentials) = credentials::get(ctx, host).await else {
        return;
    };
    let (Some(token), Some(user_id)) = (credentials.access_token(), credentials.user_id()) else {
        log(ctx, Level::Error, "Failed to set gog presence");
        return;
    };
    if caller == Caller::Op {
        arm_keep_alive(ctx, host);
    }
    let game = ctx.presence().current_game();
    let version = ctx.launch.info.app_version.clone();
    let payload = PresencePayload::online(&version, Some(game.as_str()));
    let request = presence_post_request(ctx, user_id, token, &payload);
    // A tick's POST is exit-time work the drain must see, for exactly as long as it runs.
    let _held = (caller == Caller::Tick).then(|| ctx.shutdown().register(REGISTRANT));
    match send(ctx, request, Accept::Axios2xx).await {
        Ok(response) if response.status == 204 => log(ctx, Level::Info, "GOG presence set"),
        Ok(_) => {}
        Err(error) => log(
            ctx,
            Level::Error,
            &format!("Failed to set gog presence {}", error.axios_message()),
        ),
    }
}

/// `armKeepAlive`: starts the keep-alive task unless one is running (or the app is shutting down).
fn arm_keep_alive(ctx: &GogCtx, host: &RunnerHost) {
    let state = ctx.presence();
    let cancel = {
        let mut inner = state.lock();
        if inner
            .keep_alive
            .as_ref()
            .is_some_and(|token| !token.is_cancelled())
        {
            return;
        }
        let cancel = ctx.shutdown().token().child_token();
        if cancel.is_cancelled() {
            return;
        }
        inner.keep_alive = Some(cancel.clone());
        cancel
    };
    tokio::spawn(keep_alive(ctx.clone(), host.clone(), cancel));
}

/// The keep-alive task: a tick every [`KEEP_ALIVE_PERIOD`] from one period after it armed, until `cancel` fires.
async fn keep_alive(ctx: GogCtx, host: RunnerHost, cancel: CancellationToken) {
    let mut ticker = interval_at(Instant::now() + KEEP_ALIVE_PERIOD, KEEP_ALIVE_PERIOD);
    ticker.set_missed_tick_behavior(MissedTickBehavior::Delay);
    loop {
        tokio::select! {
            biased;
            _ = cancel.cancelled() => return,
            _ = ticker.tick() => {}
        }
        tokio::select! {
            biased;
            _ = cancel.cancelled() => return,
            _ = post_status(&ctx, &host, Caller::Tick) => {}
        }
    }
}

/// `setPresence()`: posts the online status with the current game, and arms the keep-alive.
pub async fn set_presence(ctx: &GogCtx, host: &RunnerHost) {
    post_status(ctx, host, Caller::Op).await;
}

/// `deletePresence(deps, force)`: stops the keep-alive first, unconditionally (D-DRS-01), then deletes the status unless a guard
/// says not to (`disablePlaytimeSync`, `disableGOGPresence` without `force`, signed out, offline, no credentials).
pub async fn delete_presence(ctx: &GogCtx, host: &RunnerHost, force: bool) {
    ctx.presence().clear_keep_alive();
    let (disable_playtime_sync, disable_presence) = settings_flags(ctx);
    if disable_playtime_sync
        || (!force && disable_presence)
        || !user::is_logged_in(ctx)
        || !ctx.launch.engine.is_online()
    {
        return;
    }
    let Some(credentials) = credentials::get(ctx, host).await else {
        return;
    };
    let (Some(token), Some(user_id)) = (credentials.access_token(), credentials.user_id()) else {
        log(ctx, Level::Error, "Failed to delete gog presence");
        return;
    };
    let request = presence_delete_request(ctx, user_id, token);
    match send(ctx, request, Accept::Axios2xx).await {
        Ok(response) if response.status == 204 => log(ctx, Level::Info, "GOG presence deleted"),
        Ok(_) => {}
        Err(error) => log(
            ctx,
            Level::Error,
            &format!("Failed to delete gog presence {}", error.axios_message()),
        ),
    }
}

/// The launch hook `gog.setPresence(appName)`: the game becomes the current one, then the status is posted.
pub async fn hook_set_presence(ctx: &GogCtx, host: &RunnerHost, app_name: &str) {
    ctx.presence().set_current_game(app_name);
    set_presence(ctx, host).await;
}

/// The launch hook `gog.clearPresence()`: no game, then the status is posted.
pub async fn hook_clear_presence(ctx: &GogCtx, host: &RunnerHost) {
    hook_set_presence(ctx, host, "").await;
}

/// The boot's `settingChanged` listener for `disableGOGPresence`: switched off for good deletes the status (forced), switched on
/// again posts it.
pub async fn setting_changed(ctx: &GogCtx, host: &RunnerHost, disabled: bool) {
    if disabled {
        delete_presence(ctx, host, true).await;
    } else {
        set_presence(ctx, host).await;
    }
}

/// The boot's `setGogPresenceWhenOnline`: posts now when online, otherwise owes it to [`on_online`].
pub async fn set_when_online(ctx: &GogCtx, host: &RunnerHost) {
    if ctx.launch.engine.is_online() {
        set_presence(ctx, host).await;
    } else {
        ctx.presence().owe_presence();
    }
}

/// The online transition: pays what the boot owed (the presence set, the queued playtime drain). Each is paid once.
pub async fn on_online(ctx: &GogCtx, host: &RunnerHost) {
    if ctx.presence().take_owed_presence() {
        set_presence(ctx, host).await;
    }
    if ctx.presence().take_owed_playtime_drain() {
        playtime::drain(ctx, host).await;
    }
}

/// The quit-time delete (Decision 2): [`delete_presence`] under `bound`, answering `true` when it overran. It is not raced against
/// the shutdown token (the exit has already fired it), and an overrun request is dropped, not awaited.
pub async fn quit_drain(ctx: &GogCtx, host: &RunnerHost, bound: Duration) -> bool {
    timeout(bound, delete_presence(ctx, host, false))
        .await
        .is_err()
}

/// An app name that becomes part of a URL: a plain name, or the fixed `<op>:bad-args` (the name is never echoed).
fn plain(op: &str, app_name: &str) -> Result<(), String> {
    if is_plain_app_name(app_name) {
        Ok(())
    } else {
        Err(format!("{op}:bad-args"))
    }
}

/// An op whose arguments are `[x?, host]`: the missing first argument becomes `null`, so the strict decode sees two.
fn pad_leading(args: &[Value], op: &str) -> Result<Vec<Value>, String> {
    match args {
        [host] => Ok(vec![Value::Null, host.clone()]),
        [first, host] => Ok(vec![first.clone(), host.clone()]),
        _ => Err(format!("{op}:bad-args")),
    }
}

/// Answers this slice's ops. A name no arm routes answers the fixed `<op>:unrouted`.
pub fn route<'a>(op: &'a str, args: &'a [Value], ctx: &'a GogCtx) -> RouteFuture<'a> {
    Box::pin(async move {
        match op {
            // `setPresence` (and the launch hook): `[appName?, host]`. With an app name it becomes the current game first.
            "gog_presence_set" => {
                let padded = pad_leading(args, op)?;
                let args = &padded[..];
                let (app_name, host) = decode::<(Option<String>, RunnerHost)>(op, args)?;
                match app_name {
                    Some(app) if is_plain_app_name(&app) => {
                        hook_set_presence(ctx, &host, &app).await
                    }
                    Some(_) => return Err(format!("{op}:bad-args")),
                    None => set_presence(ctx, &host).await,
                }
                Ok(Value::Null)
            }
            // `deletePresence(deps, force)`: `[force?, host]`.
            "gog_presence_delete" => {
                let padded = pad_leading(args, op)?;
                let args = &padded[..];
                let (force, host) = decode::<(Option<bool>, RunnerHost)>(op, args)?;
                delete_presence(ctx, &host, force.unwrap_or(false)).await;
                Ok(Value::Null)
            }
            // The `disableGOGPresence` listener: `[disabled, host]`.
            "gog_presence_setting_changed" => {
                let (disabled, host) = decode::<(bool, RunnerHost)>(op, args)?;
                setting_changed(ctx, &host, disabled).await;
                Ok(Value::Null)
            }
            // `updateGOGPlaytime(start, end)`: `[appName, startIso, endIso, host]`. Answers null; a time that is not a date is the
            // fixed `failed`.
            "gog_playtime_update" => {
                let (app_name, start, end, host) =
                    decode::<(String, String, String, RunnerHost)>(op, args)?;
                plain(op, &app_name)?;
                match playtime::update_gog_playtime(ctx, &host, &app_name, &start, &end).await {
                    Ok(()) => Ok(Value::Null),
                    Err(category) => Err(format!("{op}:{category}")),
                }
            }
            // `syncQueuedPlaytime`: `[host]`. Answers null whatever the drain did.
            "gog_playtime_drain" => {
                let (host,) = decode::<(RunnerHost,)>(op, args)?;
                playtime::drain(ctx, &host).await;
                Ok(Value::Null)
            }
            // `getGOGPlaytime`: `[appName, host]`. Answers the total played (`time_sum`), or null.
            "gog_playtime_get" => {
                let (app_name, host) = decode::<(String, RunnerHost)>(op, args)?;
                plain(op, &app_name)?;
                Ok(playtime::get_playtime(ctx, &host, &app_name)
                    .await
                    .unwrap_or(Value::Null))
            }
            // `getAchievements(lang)`: `[appName, lang?, host]`. Answers GOG's list, `[]` when there is none.
            "gog_achievements" => {
                let padded = pad_middle(args, op)?;
                let args = &padded[..];
                let (app_name, lang, host) =
                    decode::<(String, Option<String>, RunnerHost)>(op, args)?;
                plain(op, &app_name)?;
                Ok(
                    achievements::achievements(ctx, &host, &app_name, lang.as_deref())
                        .await
                        .to_value(),
                )
            }
            // `clearAchievementCache(appName)`, or the whole cache with no app: `[appName?]`. Answers null.
            "gog_achievements_clear" => {
                let padded = if args.is_empty() {
                    vec![Value::Null]
                } else {
                    args.to_vec()
                };
                let args = &padded[..];
                let (app_name,) = decode::<(Option<String>,)>(op, args)?;
                if let Some(app) = &app_name {
                    plain(op, app)?;
                }
                achievements::clear(ctx, app_name.as_deref());
                Ok(Value::Null)
            }
            _ => Err(format!("{op}:unrouted")),
        }
    })
}

/// `[app, host]` or `[app, lang, host]`: the left-out middle argument becomes `null`.
fn pad_middle(args: &[Value], op: &str) -> Result<Vec<Value>, String> {
    match args {
        [app, host] => Ok(vec![app.clone(), Value::Null, host.clone()]),
        [app, lang, host] => Ok(vec![app.clone(), lang.clone(), host.clone()]),
        _ => Err(format!("{op}:bad-args")),
    }
}
