//! The GOG playtime sessions (`GOGGame.updateGOGPlaytime`, `getGOGPlaytime`, `GOGLibraryManager.postPlaytimeSession` and
//! `syncQueuedPlaytime`, `bootstrap.ts`'s lock clear and `syncQueuedPlaytimeWhenOnline`) in Rust (92-20, D-17).
//!
//! A session is posted to `gameplay.gog.com/games/<app>/users/<galaxy id>/sessions`; one that cannot be posted is appended to
//! the persisted queue `gog_playtime_sync_queue` (under the galaxy user id) and the drain posts it later. The drain guards its
//! critical section with a `lock` entry that [`LockGuard`] deletes however the drain ends, a finished loop, a cancelled one or a
//! dropped future (the TS `try/finally`, which a dropped future would skip). It holds a `gog-playtime-drain` registrant for as
//! long as it runs, checks the shutdown token before each session and races each post against it, so a cancelled drain keeps the
//! queue exactly as it read it (the `set` of the failed list is the last statement of the loop, as in the TS) and releases the lock
//! inside the drain budget.
//!
//! **Secrets.** The token is only ever in the request the builder makes; a failure logs the status, or the axios code when there
//! was no response (`ERR_NETWORK`), never a URL, a header or a body (T-92-55, T-92-104).

use std::sync::{Mutex, MutexGuard};

use gamelib_info::cache_view::{parse_js_date, CacheView};
use gamelib_launch::runner::call_runner::RunnerHost;
use gamelib_log::{Level, Prefix};
use gamelib_store::json::{Json, Obj};
use serde_json::{Number, Value};

use crate::auth::{credentials, user};
use crate::ctx::GogCtx;
use crate::http::{send, sessions_get_request, sessions_post_request, Accept, GogHttpError};
use crate::library::reads::is_plain_app_name;
use crate::stores::{cache, GogCache};

/// The registrant the drain holds for as long as it runs.
pub const DRAIN_REGISTRANT: &str = "gog-playtime-drain";

/// How a drain ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DrainEnd {
    /// The loop ran to its end and the failed list was stored.
    Finished,
    /// Nothing to do: the lock was held, there was no user, no queue, or the cache was unavailable.
    Skipped,
    /// The shutdown token fired mid-loop: the queue was kept as read and the lock released.
    Cancelled,
}

fn log(ctx: &GogCtx, prefix: Prefix, level: Level, message: &str) {
    ctx.launch.log_sink.general(prefix, level, message);
}

/// What the TS logged for a failed request: `e.response?.status ?? e.code`.
fn axios_code(error: &GogHttpError) -> String {
    match error {
        GogHttpError::Status(code) => code.to_string(),
        GogHttpError::Network => "ERR_NETWORK".to_string(),
        GogHttpError::Timeout => "ECONNABORTED".to_string(),
        GogHttpError::Cancelled => "ERR_CANCELED".to_string(),
        GogHttpError::TooLarge => "ERR_BAD_RESPONSE".to_string(),
    }
}

/// `configStore.get_nodefault('userData')`'s `galaxyUserId`: `None` when no user is stored.
fn galaxy_user_id(ctx: &GogCtx) -> Option<String> {
    match user::stored_user_data(ctx)? {
        Value::Object(data) => data
            .get("galaxyUserId")
            .and_then(Value::as_str)
            .map(str::to_string),
        _ => None,
    }
}

fn queue_cache(ctx: &GogCtx) -> Option<CacheView> {
    cache(ctx, GogCache::PlaytimeSyncQueue).ok()
}

fn empty_array() -> Json {
    Json::Arr(Vec::new())
}

/// The session as the TS builds it, `{ ...data, appName }`: `session_date`, `time`, `appName`, in that order.
fn session_item(session_date: i64, time: i64, app_name: &str) -> Json {
    let mut item = Obj::new();
    item.insert_js("session_date", Json::from(Value::from(session_date)));
    item.insert_js("time", Json::from(Value::from(time)));
    item.insert_js("appName", Json::Str(app_name.to_string()));
    Json::Obj(item)
}

/// The queue under a user, an array. Delta `gog-playtime-queue-never-expires`: the TS read it with `playtimeSyncQueue.get(
/// galaxyUserId, [])`, and `CacheStore.get` deletes a key older than the cache's 360 minutes and answers the fallback, so a session
/// queued while offline and not posted within six hours was lost (and so was everything queued with it, the whole array being one
/// key). The queue is user data, not a cache: it is read through `entries()`, which applies no lifespan, by the drain and by the
/// append alike.
fn read_queue(queue: &CacheView, galaxy: &str) -> Vec<Json> {
    queue
        .entries()
        .into_iter()
        .find_map(|(key, value)| (key == galaxy).then_some(value))
        .and_then(|value| match value {
            Json::Arr(items) => Some(items),
            _ => None,
        })
        .unwrap_or_default()
}

/// Serialises every read-modify-write of the playtime queue in this process (WR-02): the append and the drain's final write.
/// One lock for all contexts, since the queue is a file under the profile and a process has one profile; a held guard spans a
/// read and a `set` and never an `.await`, so it is never held while a post is in flight.
static QUEUE_WRITE: Mutex<()> = Mutex::new(());

fn queue_write_guard() -> MutexGuard<'static, ()> {
    QUEUE_WRITE.lock().unwrap_or_else(|e| e.into_inner())
}

/// `alreadySetData.push(item); set(galaxyUserId, alreadySetData)`, under [`QUEUE_WRITE`] so a drain's final write cannot land
/// between the read and the set (WR-02).
fn append_to_queue(ctx: &GogCtx, galaxy: &str, item: Json) {
    let Some(queue) = queue_cache(ctx) else {
        return;
    };
    let _write = queue_write_guard();
    let mut items = read_queue(&queue, galaxy);
    items.push(item);
    let _ = queue.set(galaxy, Json::Arr(items));
}

/// `postPlaytimeSession`: the status the POST answered, or `None` for no answer (no user, no credentials, a refusal, an error). The
/// failure lines are the TS's, with the request's status or code only.
async fn post_session(ctx: &GogCtx, host: &RunnerHost, session: &Json) -> Option<u16> {
    let Some(galaxy) = galaxy_user_id(ctx) else {
        log(
            ctx,
            Prefix::Gog,
            Level::Error,
            "No userData, unable to post new session",
        );
        return None;
    };
    let Some(credentials) = credentials::get(ctx, host).await else {
        log(
            ctx,
            Prefix::Gog,
            Level::Error,
            "Couldn't fetch credentials, unable to post new session",
        );
        return None;
    };
    let token = credentials.access_token()?;
    let app_name = session.get("appName").and_then(Json::as_str)?;
    let number = |key: &str| match session.get(key).map(Json::to_value) {
        Some(Value::Number(n)) => Some(n),
        _ => None,
    };
    let (session_date, time): (Number, Number) = (number("session_date")?, number("time")?);
    if !is_plain_app_name(app_name) {
        return None;
    }
    let request = sessions_post_request(app_name, &galaxy, token, &session_date, &time);
    match send(ctx, request, Accept::Axios2xx).await {
        Ok(response) => Some(response.status),
        Err(error) => {
            log(
                ctx,
                Prefix::Gog,
                Level::Debug,
                &format!("Failed to post session {}", axios_code(&error)),
            );
            None
        }
    }
}

/// `GOGGame.updateGOGPlaytime(start, end)` for `app_name`: posts the session, or queues it (offline, or the post failed).
/// A session under a minute is dropped. The two times are ISO 8601 text; an unreadable one is the fixed `failed`.
pub async fn update_gog_playtime(
    ctx: &GogCtx,
    host: &RunnerHost,
    app_name: &str,
    start: &str,
    end: &str,
) -> Result<(), &'static str> {
    let (Some(start_ms), Some(end_ms)) = (parse_js_date(start), parse_js_date(end)) else {
        return Err("failed");
    };
    let session_date = start_ms.div_euclid(1000);
    let time = (end_ms - start_ms).div_euclid(60_000);
    // It makes no sense to post 0 minutes of playtime.
    if time < 1 {
        return Ok(());
    }
    let Some(galaxy) = galaxy_user_id(ctx) else {
        log(
            ctx,
            Prefix::Gog,
            Level::Warning,
            "Unable to post session, userData not present",
        );
        return Ok(());
    };
    let item = session_item(session_date, time, app_name);
    if !ctx.launch.engine.is_online() {
        log(
            ctx,
            Prefix::Gog,
            Level::Warning,
            "App offline, unable to post new session at this time",
        );
        append_to_queue(ctx, &galaxy, item);
        ctx.presence().owe_playtime_drain();
        return Ok(());
    }
    if post_session(ctx, host, &item).await != Some(201) {
        log(ctx, Prefix::Gog, Level::Error, "Failed to post session");
        append_to_queue(ctx, &galaxy, item);
        return Ok(());
    }
    log(
        ctx,
        Prefix::Gog,
        Level::Info,
        "Posted session to gameplay.gog.com",
    );
    Ok(())
}

/// Deletes the `lock` entry when dropped, however the drain ends.
struct LockGuard {
    ctx: GogCtx,
}

impl Drop for LockGuard {
    fn drop(&mut self) {
        if let Some(queue) = queue_cache(&self.ctx) {
            let _ = queue.delete("lock");
        }
    }
}

/// The contexts with a drain in flight in this process, by the address of their launch context (the `runner.rs` `ACTIVITY`
/// precedent: two contexts in one process never share it). WR-02: the persisted `lock` is checked and then set in two cache
/// operations, so two drains started at once (`on_online`, `drain_when_online`, the `gog_playtime_drain` op on different workers)
/// could both pass the check and post the same sessions twice; the atomic insert here is the single flight, and the persisted
/// `lock` stays for crash detection (`clear_stranded_lock`).
static DRAINS_IN_FLIGHT: Mutex<Vec<usize>> = Mutex::new(Vec::new());

/// A drain's place in [`DRAINS_IN_FLIGHT`]; leaves it when dropped, on every exit path including a dropped future.
struct FlightGuard(usize);

impl FlightGuard {
    /// Enters the set, or `None` when this context already has a drain in flight.
    fn enter(ctx: &GogCtx) -> Option<FlightGuard> {
        let owner = std::sync::Arc::as_ptr(&ctx.launch) as usize;
        let mut flying = DRAINS_IN_FLIGHT.lock().unwrap_or_else(|e| e.into_inner());
        if flying.contains(&owner) {
            return None;
        }
        flying.push(owner);
        Some(FlightGuard(owner))
    }
}

impl Drop for FlightGuard {
    fn drop(&mut self) {
        let mut flying = DRAINS_IN_FLIGHT.lock().unwrap_or_else(|e| e.into_inner());
        flying.retain(|owner| *owner != self.0);
    }
}

/// Whether a drain holds the queue right now. Delta `gog-playtime-lock-expires`: the TS asked `playtimeSyncQueue.has('lock')`, which
/// has no expiry check (the `CacheStore` only expires a key inside `get()`), so a `lock` left by a sync that died stayed for
/// good and the queue was never drained again; here the lock is a cache entry with the cache's own lifespan (360 minutes) and
/// an older one no longer blocks.
fn lock_held(queue: &CacheView) -> bool {
    queue.get_opt("lock").is_some()
}

/// The queue of a user as the drain reads it.
fn drain_queue(queue: &CacheView, galaxy: &str) -> Vec<Json> {
    read_queue(queue, galaxy)
}

/// What `current` holds beyond `snapshot`: a multiset difference by value (each snapshot entry removes one equal entry, the first),
/// so two sessions equal in value are two entries and a late one equal to a posted one is kept.
fn sessions_added_since(snapshot: &[Json], mut current: Vec<Json>) -> Vec<Json> {
    for posted in snapshot {
        if let Some(at) = current.iter().position(|item| item == posted) {
            current.remove(at);
        }
    }
    current
}

/// `GOGLibraryManager.syncQueuedPlaytime`: posts every queued session, keeps the ones that failed. Holds the `lock` entry and a
/// `gog-playtime-drain` registrant while it runs; a shutdown mid-loop keeps the queue as read.
pub async fn drain(ctx: &GogCtx, host: &RunnerHost) -> DrainEnd {
    // WR-02: one drain in flight per context in this process, decided by an atomic insert before the persisted lock is looked at.
    let Some(_flight) = FlightGuard::enter(ctx) else {
        return DrainEnd::Skipped;
    };
    let Some(queue) = queue_cache(ctx) else {
        return DrainEnd::Skipped;
    };
    if lock_held(&queue) {
        return DrainEnd::Skipped;
    }
    let Some(galaxy) = galaxy_user_id(ctx) else {
        log(
            ctx,
            Prefix::Gog,
            Level::Error,
            "Unable to syncQueued playtime, userData not present",
        );
        return DrainEnd::Skipped;
    };
    let sessions = drain_queue(&queue, &galaxy);
    if sessions.is_empty() {
        return DrainEnd::Skipped;
    }
    let _registrant = ctx.shutdown().register(DRAIN_REGISTRANT);
    let token = ctx.shutdown().token();
    if queue.set("lock", empty_array()).is_err() {
        return DrainEnd::Skipped;
    }
    let guard = LockGuard { ctx: ctx.clone() };
    let mut failed: Vec<Json> = Vec::new();
    for session in &sessions {
        if token.is_cancelled() {
            return DrainEnd::Cancelled;
        }
        // Delta `gog-playtime-drain-offline-skips-post` (quirk e): an offline session joins `failed` once and is not posted. The TS
        // pushed it and then posted it anyway, so a session posted while the connection flickered stayed queued and was sent
        // again, and a run offline throughout pushed each session twice and asked for credentials each time.
        if !ctx.launch.engine.is_online() {
            failed.push(session.clone());
            continue;
        }
        let response = tokio::select! {
            biased;
            _ = token.cancelled() => return DrainEnd::Cancelled,
            response = post_session(ctx, host, session) => response,
        };
        if response != Some(201) {
            log(ctx, Prefix::Gog, Level::Error, "Failed to post session");
            failed.push(session.clone());
        }
    }
    // WR-02: a session queued while this drain was posting is not in `sessions`; the final write keeps it (after the ones that
    // failed) instead of overwriting the queue with `failed` alone. Under the queue's write lock the re-read and the set cannot
    // be split by an append.
    let count = failed.len();
    {
        let _write = queue_write_guard();
        let late = sessions_added_since(&sessions, read_queue(&queue, &galaxy));
        failed.extend(late);
        let _ = queue.set(&galaxy, Json::Arr(failed));
    }
    drop(guard);
    log(
        ctx,
        Prefix::Gog,
        Level::Info,
        &format!("Finished posting sessions to gameplay.gog.com failed: {count}"),
    );
    DrainEnd::Finished
}

/// `clearStrandedPlaytimeSyncLock`: a `lock` left by a sync that died mid-flight is cleared at boot, with a warning; a normal boot
/// logs nothing.
pub fn clear_stranded_lock(ctx: &GogCtx) {
    let Some(queue) = queue_cache(ctx) else {
        return;
    };
    // Whatever its age: a boot has no sync in flight, so any lock is stranded.
    if !queue.has("lock") {
        return;
    }
    if queue.delete("lock").is_err() {
        log(
            ctx,
            Prefix::Backend,
            Level::Warning,
            "[bootstrap] clearStrandedPlaytimeSyncLock() failed",
        );
        return;
    }
    log(
        ctx,
        Prefix::Backend,
        Level::Warning,
        "[bootstrap] Cleared a stranded GOG playtime sync lock left by an interrupted sync",
    );
}

/// `syncQueuedPlaytimeWhenOnline`: with the playtime sync disabled, a debug line; otherwise the drain runs now when online and
/// is owed to the online transition when not. `true` when a run was registered (the TS `runOnceWhenOnline` call).
pub async fn drain_when_online(ctx: &GogCtx, host: &RunnerHost) -> bool {
    let (disable_playtime_sync, _) = crate::presence::settings_flags(ctx);
    if disable_playtime_sync {
        log(
            ctx,
            Prefix::Backend,
            Level::Debug,
            "Skipping playtime sync queue upload - playtime sync disabled",
        );
        return false;
    }
    if ctx.launch.engine.is_online() {
        drain(ctx, host).await;
    } else {
        ctx.presence().owe_playtime_drain();
    }
    true
}

/// `GOGGame.getGOGPlaytime`: the `time_sum` of the game's sessions, or `None` offline, without credentials or a user, or when the
/// request failed (a warning with the status or code).
pub async fn get_playtime(ctx: &GogCtx, host: &RunnerHost, app_name: &str) -> Option<Value> {
    if !ctx.launch.engine.is_online() {
        return None;
    }
    let credentials = credentials::get(ctx, host).await;
    let galaxy = galaxy_user_id(ctx);
    let (credentials, galaxy) = (credentials?, galaxy?);
    let token = credentials.access_token()?;
    let request = sessions_get_request(app_name, &galaxy, token);
    match send(ctx, request, Accept::Axios2xx).await {
        Ok(response) => {
            let data: Value = serde_json::from_slice(&response.body).ok()?;
            data.get("time_sum").cloned()
        }
        Err(error) => {
            log(
                ctx,
                Prefix::Gog,
                Level::Warning,
                &format!(
                    "Failed attempt to get playtime of {app_name} {}",
                    axios_code(&error)
                ),
            );
            None
        }
    }
}
