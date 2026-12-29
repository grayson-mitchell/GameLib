//! `GOGLibraryManager.refresh` (library.ts 555-779): the single-flight library refresh and its passes.
//!
//! # One flight, at most three passes (D-11, parity)
//!
//! A refresh asked for while one is in flight joins it and gets its answer ([`begin`]); one asked for after it ended starts a
//! new flight. The flight is a task of its own that holds a `gog-library-refresh` shutdown registrant for exactly its run and
//! ends when the token is cancelled, so a caller that went away leaves the others answered and an exit never waits on a fetch.
//!
//! A flight runs passes until one finishes without a clear landing in it, at most [`MAX_REFRESH_PASSES`]. The pass builds
//! everything in memory (the in-memory library, the api-info [`Batch`] and the persisted list) and writes the two caches once,
//! at its end; a pass that finds a clear landed drops its batch and writes nothing, and the flight runs another from what the
//! clear left. Three such passes end the flight with an error line and no write.
//!
//! # The clear generation (Decision 1)
//!
//! `CacheView` hides the store's `rev`, so [`LibraryState`] counts the clears itself: one listener on the host
//! ([`StoreHost::on_any_change`]) counts every clear applied to `gog_library` or `gog_api_info`, whoever made it (a sign-out, a
//! version change, Clear Cache), with no library call. The host delivers on a thread of its own, so each read of the count follows
//! a barrier, a [`StoreHost::post`] that is answered after every change already queued (bounded: no answer in time is taken for a
//! clear). A clear of a cache that holds nothing changes nothing and so is not counted; what such a clear can leave stale is only
//! a refresh that began from empty caches, and the one that matters, a sign-out, is read as `isLoggedIn` going false.
//!
//! # Writing nothing on a cancel
//!
//! Every write of a pass (the installed list, the api-info document, the persisted list) sits between awaits that are dropped
//! with the flight when the token is cancelled, and the last two are made together with no await between them, so a cancelled
//! flight never leaves one written and the other not.

use std::collections::HashMap;
use std::future::Future;
use std::sync::atomic::Ordering;
use std::sync::{Mutex, MutexGuard};
use std::time::Duration;

use gamelib_core::paths::{LogRunner, LogTarget};
use gamelib_launch::runner::call_runner::RunnerHost;
use gamelib_log::{Entry, Level, Prefix, TargetBatch};
use gamelib_store::host::OpSummary;
use gamelib_store::json::Json;
use tokio::sync::watch;

use super::gamesdb::{
    get_galaxy_library, get_gamesdb_data, get_save_sync_location, gog_to_unified_info, Batch,
    GamesdbAnswer, RETRY_SLEEP,
};
use super::overlay::{object, refresh_installed_inner, REDIST_APP_NAME};
use super::{
    app_name_of, is_online, load_local, log, stored_games, write_failed, LibraryEvent, LibraryState,
};
use crate::auth::{credentials, user};
use crate::ctx::GogCtx;
use crate::stores::{cache, GogCache};

/// Passes one flight may spend on clears landing in it, so a boot-time refresh stays bounded.
pub const MAX_REFRESH_PASSES: u32 = 3;

/// How many tries one game's gamesdb answer gets.
const GAMESDB_TRIES: u32 = 5;

/// How long a barrier waits for the host's dispatcher before it takes the answer for "a clear landed".
const SETTLE_BOUND: Duration = Duration::from_secs(2);

/// The store keys the clear listener counts.
const COUNTED_STORES: [&str; 2] = ["store_cache/gog_library", "store_cache/gog_api_info"];

/// What the caller of a refresh is told.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RefreshEnd {
    /// The flight ran to its end (written or not: the answer is the TS's `defaultExecResult` either way).
    Done,
    /// The shutdown token was cancelled: nothing more was written.
    Cancelled,
}

/// What the caller may set: the TS read `config.getSettings().disableLogs` itself.
#[derive(Debug, Clone, Copy, Default)]
pub struct RefreshOptions {
    pub disable_logs: bool,
}

/// The refresh in flight: its id (a later flight must not clear the slot of an earlier one) and the channel its answer arrives
/// on.
#[derive(Debug)]
pub(crate) struct Flight {
    id: u64,
    rx: watch::Receiver<Option<RefreshEnd>>,
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|e| e.into_inner())
}

/// How one pass ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum PassEnd {
    /// It wrote what it had to, or had nothing to write.
    Done,
    /// A clear landed in it and it wrote nothing.
    Cleared,
}

// ---------------------------------------------------------------------------------------------------------
// The flight
// ---------------------------------------------------------------------------------------------------------

/// `refresh()`. Asked while a flight is in flight, it joins that flight; otherwise it starts one. The join or the start happens
/// when this is CALLED (as the TS `refresh()` registers `refreshInFlight` before its first await), not when the future is first
/// polled, so a caller that creates the future and awaits it later still joined the flight that was in flight.
///
/// Must be called inside a tokio runtime (the flight is a task of the runtime).
pub fn begin(
    ctx: &GogCtx,
    host: &RunnerHost,
    options: &RefreshOptions,
) -> impl Future<Output = RefreshEnd> + Send + 'static {
    let state = ctx.library();
    ensure_listener(ctx);
    let mut rx = {
        let mut slot = lock(&state.flight);
        match slot.as_ref() {
            Some(flight) => flight.rx.clone(),
            None => {
                let id = state.flights_started.fetch_add(1, Ordering::SeqCst) + 1;
                let (tx, rx) = watch::channel(None);
                *slot = Some(Flight { id, rx: rx.clone() });
                let registrant = ctx.shutdown().register("gog-library-refresh");
                let leader = ctx.clone();
                let host = host.clone();
                let options = *options;
                tokio::spawn(async move {
                    let _registrant = registrant;
                    let token = leader.shutdown().token();
                    leader.library().emit(LibraryEvent::Flight);
                    let end = tokio::select! {
                        biased;
                        _ = token.cancelled() => RefreshEnd::Cancelled,
                        end = run_passes(&leader, &host, &options) => end,
                    };
                    {
                        let mut slot = lock(&leader.library().flight);
                        if slot.as_ref().is_some_and(|f| f.id == id) {
                            *slot = None;
                        }
                    }
                    let _ = tx.send(Some(end));
                });
                rx
            }
        }
    };
    async move {
        loop {
            if let Some(end) = *rx.borrow() {
                return end;
            }
            if rx.changed().await.is_err() {
                // The flight's task ended without an answer (it panicked, or the runtime went away).
                return RefreshEnd::Cancelled;
            }
        }
    }
}

/// [`begin`], awaited.
pub async fn refresh(ctx: &GogCtx, host: &RunnerHost, options: &RefreshOptions) -> RefreshEnd {
    begin(ctx, host, options).await
}

/// `refreshUntilNoClear`: passes until one finishes without a clear landing in it, at most [`MAX_REFRESH_PASSES`].
async fn run_passes(ctx: &GogCtx, host: &RunnerHost, options: &RefreshOptions) -> RefreshEnd {
    for pass_number in 1..=MAX_REFRESH_PASSES {
        let mut changed = false;
        let end = pass(ctx, host, options, &mut changed).await;
        ctx.library().lock().commit(changed);
        if end == PassEnd::Done {
            return RefreshEnd::Done;
        }
        if pass_number < MAX_REFRESH_PASSES {
            log(
                ctx,
                Prefix::Gog,
                Level::Info,
                "GOG caches were cleared during the library refresh, refreshing again",
            );
        }
    }
    log(
        ctx,
        Prefix::Gog,
        Level::Error,
        &format!(
            "GOG caches were cleared during each of {MAX_REFRESH_PASSES} library refresh passes, leaving them empty"
        ),
    );
    RefreshEnd::Done
}

// ---------------------------------------------------------------------------------------------------------
// The clear generation
// ---------------------------------------------------------------------------------------------------------

/// Registers the one listener that counts clears of the two caches, once per [`LibraryState`].
fn ensure_listener(ctx: &GogCtx) {
    let state: &LibraryState = ctx.library();
    if state.listening.swap(true, Ordering::SeqCst) {
        return;
    }
    let clears = state.clears.clone();
    ctx.launch
        .engine
        .host
        .on_any_change(Box::new(move |change| {
            if matches!(change.op, OpSummary::Clear)
                && COUNTED_STORES.contains(&change.store.as_str())
            {
                clears.fetch_add(1, Ordering::SeqCst);
            }
        }));
}

/// What a pass compares against to learn a clear (or a sign-out) landed in it.
#[derive(Debug, Clone, Copy)]
struct Generation {
    clears: u64,
    signed_in: bool,
}

/// A barrier: waits until the host's dispatcher has delivered every change queued before this call. `false` when it did not
/// answer in [`SETTLE_BOUND`]. The wait is a blocking one on a thread of its own, so a test's paused clock cannot run it out.
async fn settle(ctx: &GogCtx) -> bool {
    let (tx, rx) = std::sync::mpsc::channel::<()>();
    ctx.launch.engine.host.post(Box::new(move || {
        let _ = tx.send(());
    }));
    tokio::task::spawn_blocking(move || rx.recv_timeout(SETTLE_BOUND).is_ok())
        .await
        .unwrap_or(false)
}

async fn generation(ctx: &GogCtx) -> Generation {
    settle(ctx).await;
    Generation {
        clears: ctx.library().clears.load(Ordering::SeqCst),
        signed_in: user::is_logged_in(ctx),
    }
}

/// Whether a clear or a sign-out landed since `at`. No answer from the barrier counts as one (the pass restarts, and the passes
/// are capped).
async fn moved_since(ctx: &GogCtx, at: &Generation) -> bool {
    if !settle(ctx).await {
        return true;
    }
    ctx.library().clears.load(Ordering::SeqCst) != at.clears
        || (at.signed_in && !user::is_logged_in(ctx))
}

// ---------------------------------------------------------------------------------------------------------
// One pass
// ---------------------------------------------------------------------------------------------------------

/// The `gog-redist` entry every refresh adds (`redistGameInfo`).
fn redist_entry() -> Json {
    object(vec![
        ("app_name", Json::Str(REDIST_APP_NAME.to_string())),
        ("runner", Json::Str("gog".to_string())),
        ("title", Json::Str("Galaxy Common Redistributables".to_string())),
        ("canRunOffline", Json::Bool(true)),
        ("install", object(vec![("is_dlc", Json::Bool(true))])),
        ("is_installed", Json::Bool(true)),
        (
            "art_cover",
            Json::Str("https://images.gog-statics.com/516af877f6a03199526d1ce5a76358b8f85f6b828764cf46c820f77ae8832fc5.jpg".to_string()),
        ),
        (
            "art_square",
            Json::Str("https://cdn2.steamgriddb.com/file/sgdb-cdn/grid/5fa80a0fb5ff0b2aaca6730ba213219b.png".to_string()),
        ),
    ])
}

/// `String(value)` of an id field.
fn id_text(value: Option<&Json>) -> String {
    match value {
        Some(Json::Str(text)) => text.clone(),
        Some(Json::Num(number)) => number.to_js_text(),
        _ => "undefined".to_string(),
    }
}

/// The cheapest stand-in for `localeCompare` over the log lines: the lowercased text, symbols and digits before letters. The
/// list is a log's, so an exotic collation order costs a line's place and nothing else.
fn collation_key(line: &str) -> Vec<(u8, char)> {
    line.to_lowercase()
        .chars()
        .map(|c| {
            let class = if c.is_alphabetic() {
                2
            } else if c.is_numeric() {
                1
            } else {
                0
            };
            (class, c)
        })
        .collect()
}

/// The `Games List` the pass writes to the gog runner log (`getRunnerLogWriter('gog')`): one line per game but the
/// redistributables, sorted case-insensitively. `rotate` is never claimed here: the runner's own writer owns the file's rotation.
fn write_games_list(ctx: &GogCtx, games: &[Json], options: &RefreshOptions) {
    let mut lines: Vec<String> = Vec::new();
    for game in games {
        let title = game
            .get("title")
            .and_then(Json::as_str)
            .unwrap_or("undefined");
        if title == "Galaxy Common Redistributables" {
            continue;
        }
        let name = app_name_of(game).unwrap_or("undefined");
        let mut line = format!("* {title} (App name: {name})");
        let dlc = game
            .get("install")
            .and_then(|i| i.get("is_dlc"))
            .is_some_and(super::info_file::is_truthy);
        if dlc {
            line.push_str(" - DLC");
        }
        lines.push(line);
    }
    lines.sort_by_key(|line| collation_key(line));
    let content = format!(
        "Games List:\n{}\n\nTotal: {}\n",
        lines.join("\n"),
        lines.len()
    );
    if options.disable_logs {
        return;
    }
    let (ts, tz) = ctx.launch.log_sink.stamp();
    ctx.launch.log_sink.submit(vec![TargetBatch {
        target: LogTarget::Runner(LogRunner::Gog),
        rotate: false,
        entries: vec![Entry::Line {
            ts,
            tz,
            level: Level::Info,
            prefix: Prefix::General,
            msg: content,
        }],
    }]);
}

/// `refreshPass`.
async fn pass(
    ctx: &GogCtx,
    host: &RunnerHost,
    options: &RefreshOptions,
    changed: &mut bool,
) -> PassEnd {
    if !user::is_logged_in(ctx) {
        // Signed out, the library cache still lists the installed games a sign-out kept
        // (debug/signed-out-installed-games-hidden): their install records need no account, so the overlay is loaded.
        let mut state = ctx.library().lock();
        refresh_installed_inner(ctx, &mut state, changed);
        return PassEnd::Done;
    }
    {
        let mut state = ctx.library().lock();
        refresh_installed_inner(ctx, &mut state, changed);
    }
    load_local(ctx, host, changed).await;
    ctx.library()
        .lock()
        .set_game(changed, REDIST_APP_NAME, redist_entry());

    if !is_online(ctx) {
        return PassEnd::Done;
    }

    let Some(credentials) = credentials::get(ctx, host).await else {
        return PassEnd::Done;
    };
    log(ctx, Prefix::Gog, Level::Info, "Getting GOG library");
    let (Some(access_token), Some(user_id)) = (credentials.access_token(), credentials.user_id())
    else {
        log(
            ctx,
            Prefix::Gog,
            Level::Error,
            "There was an error Loading games library",
        );
        return PassEnd::Done;
    };
    let (access_token, user_id) = (access_token.to_string(), user_id.to_string());
    let api_array = get_galaxy_library(ctx, &user_id, &access_token).await;
    if api_array.is_empty() {
        log(
            ctx,
            Prefix::Gog,
            Level::Error,
            "There was an error Loading games library",
        );
        return PassEnd::Done;
    }
    let filtered: Vec<&Json> = api_array
        .iter()
        .filter(|entry| entry.get("platform_id").and_then(Json::as_str) == Some("gog"))
        .collect();

    let mut games_objects: Vec<Json> = vec![redist_entry()];
    // A cache clear (the version change, Clear Cache, a GOG sign-out) can land while this pass awaits the per-game fetches below.
    // The batch and `games_objects` then predate it: committing them would write an emptied api-info file next to a full
    // library one. The generation is read with nothing awaited between here and the batch opening, so every clear after it is seen.
    let at = generation(ctx).await;
    // What the store holds now: a game whose fetch fails below keeps this entry rather than vanishing from the library
    // (debug/gog-offline-empties-cache.md).
    let cached_games: HashMap<String, Json> = stored_games(ctx)
        .into_iter()
        .filter_map(|cached| Some((app_name_of(&cached)?.to_string(), cached)))
        .collect();
    let mut failed_fetches = 0usize;
    let mut batch = Batch::open(ctx);
    for game in &filtered {
        // A clear landed: the games fetched so far are about to be thrown away, and the next pass refetches every one of them,
        // so the rest are not fetched.
        if moved_since(ctx, &at).await {
            break;
        }
        let external_id = id_text(game.get("external_id"));
        let certificate = game
            .get("certificate")
            .and_then(Json::as_str)
            .filter(|c| !c.is_empty());
        let mut retries = GAMESDB_TRIES;
        let mut fetched = false;
        while retries > 0 {
            let answer = get_gamesdb_data(
                ctx,
                &mut batch,
                "gog",
                &external_id,
                certificate,
                Some(&access_token),
            )
            .await;
            let data = match answer {
                Ok(GamesdbAnswer::Data(data)) => Some(data),
                // Delta `gog-gamesdb-404-keeps-cached-entry` (quirk (a) of 92-09): a 404 is a failed fetch, not a game that is
                // gone. It is counted for the all-fail check, the cached entry is kept, and it is not retried (GOG's answer is
                // the answer). The TS counted it as fetched and so dropped the game from the written library.
                Ok(GamesdbAnswer::NotFound) => break,
                Err(_) => {
                    retries -= 1;
                    log(
                        ctx,
                        Prefix::Gog,
                        Level::Error,
                        &format!(
                            "Error getting gamesdb data for {external_id} retries: {retries}/{GAMESDB_TRIES}"
                        ),
                    );
                    ctx.library()
                        .emit(LibraryEvent::Sleep(RETRY_SLEEP.as_millis() as u64));
                    tokio::time::sleep(RETRY_SLEEP).await;
                    continue;
                }
            };
            // The verdict the game already carries (the TS read `macArchStore`, which this crate never opens).
            let mac_arch = {
                let state = ctx.library().lock();
                state
                    .library
                    .get(&external_id)
                    .or_else(|| cached_games.get(&external_id))
                    .and_then(|entry| entry.get("mac_arch"))
                    .and_then(Json::as_str)
                    .map(str::to_string)
            };
            let unified = data.and_then(|data| gog_to_unified_info(&data, mac_arch.as_deref()));
            if let Some(mut unified) = unified {
                let Some(app_name) = app_name_of(&unified).map(str::to_string) else {
                    fetched = true;
                    break;
                };
                {
                    let state = ctx.library().lock();
                    if let (Some(old), Json::Obj(fields)) =
                        (state.library.get(&app_name), &mut unified)
                    {
                        match old.get("folder_name") {
                            Some(folder) => {
                                fields.insert_js("folder_name", folder.clone());
                            }
                            None => {
                                fields.remove("folder_name");
                            }
                        }
                    }
                }
                let installed_info = ctx
                    .library()
                    .lock()
                    .installed_games
                    .get(&external_id)
                    .cloned();
                // If the game is installed, verify whether the installed game supports cloud saves.
                if let Some(installed) = &installed_info {
                    let linux = installed.get("platform").and_then(Json::as_str) == Some("linux");
                    if !linux {
                        // An unread remote config is "no locations" here: the refresh goes on.
                        let locations = get_save_sync_location(ctx, &app_name, installed)
                            .await
                            .ok()
                            .flatten();
                        if let (Some(locations), Json::Obj(fields)) = (locations, &mut unified) {
                            if super::info_file::is_truthy(&locations) {
                                fields.insert_js("cloud_save_enabled", Json::Bool(true));
                                fields.insert_js("gog_save_location", locations);
                            }
                        }
                    }
                }
                games_objects.push(unified.clone());
                ctx.library().lock().set_game(changed, &app_name, unified);
            }
            fetched = true;
            break;
        }

        if !fetched {
            failed_fetches += 1;
            if let Some(cached) = cached_games.get(&external_id) {
                games_objects.push(cached.clone());
            }
        }
    }

    if moved_since(ctx, &at).await {
        batch.discard(ctx);
        return PassEnd::Cleared;
    }

    // Every fetch failed (a connection that dropped, GOG answering with errors): there is nothing new to store, and what was
    // assembled holds only what the cache already had. Writing it would at best rewrite the cache for nothing and at worst replace
    // it with the redistributables entry alone, so both cache files are left exactly as they were.
    if !filtered.is_empty() && failed_fetches == filtered.len() {
        log(
            ctx,
            Prefix::Gog,
            Level::Error,
            &format!(
                "Could not get data for any of the {} GOG games, keeping the cached library",
                filtered.len()
            ),
        );
        batch.discard(ctx);
        return PassEnd::Done;
    }

    batch.commit(ctx);
    let written = cache(ctx, GogCache::Library)
        .ok()
        .is_some_and(|view| view.set("games", Json::Arr(games_objects.clone())).is_ok());
    if !written {
        write_failed(ctx, "the library");
    }
    ctx.library()
        .emit(LibraryEvent::StoreSet("libraryStore", "games"));

    write_games_list(ctx, &games_objects, options);
    log(ctx, Prefix::Gog, Level::Info, "Saved games data");
    PassEnd::Done
}
