//! The refresh flight's contracts (92-18, D-11 and D-17), over an `Http` that holds the gamesdb answers until a test lets them
//! go: one flight shared by every caller that arrived while it ran, a clear landing in a pass dropping its batch (and three
//! of them ending the flight with an error and no write), and a cancel during a held fetch or a retry sleep writing nothing and
//! releasing the exit inside its budget.

mod library_golden;

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use gamelib_core::shutdown::ExitBudget;
use gamelib_gog::ctx::GogCtx;
use gamelib_gog::http::{Http, HttpFuture, Request, Response};
use gamelib_gog::library::clear_cache::clear_cache;
use gamelib_gog::library::refresh::{self, RefreshEnd, RefreshOptions};
use gamelib_gog::library::LibraryEvent;
use gamelib_gog::stores::{cache, GogCache};
use gamelib_launch::runner::call_runner::RunnerHost;
use gamelib_store::json::Json;
use library_golden::{auth_cached_runner, quick, sign_in, Quick};
use serde_json::{json, Value};
use tokio::sync::{Notify, Semaphore};

/// Longest any step of these tests waits for another.
const LIMIT: Duration = Duration::from_secs(30);

/// GOG, as far as the refresh asks: one game in the galaxy listing, and a gamesdb answer that waits for a permit (or, in
/// `failing` mode, is a 500).
struct FlightHttp {
    galaxy_gets: AtomicUsize,
    gamesdb_gets: AtomicUsize,
    /// Gamesdb requests that have arrived (answered or held).
    arrived: AtomicUsize,
    gate: Semaphore,
    failing: bool,
}

impl FlightHttp {
    fn new(failing: bool) -> Arc<FlightHttp> {
        Arc::new(FlightHttp {
            galaxy_gets: AtomicUsize::new(0),
            gamesdb_gets: AtomicUsize::new(0),
            arrived: AtomicUsize::new(0),
            gate: Semaphore::new(0),
            failing,
        })
    }

    fn json(body: Value) -> Response {
        Response {
            status: 200,
            headers: vec![("etag".to_string(), "W/\"e\"".to_string())],
            body: serde_json::to_vec(&body).unwrap(),
        }
    }
}

impl Http for FlightHttp {
    fn send(&self, request: Request) -> HttpFuture<'_> {
        Box::pin(async move {
            if request.url.contains("galaxy-library") {
                self.galaxy_gets.fetch_add(1, Ordering::SeqCst);
                return Ok(FlightHttp::json(json!({
                    "items": [{ "platform_id": "gog", "external_id": "1000000001", "certificate": "c" }]
                })));
            }
            self.arrived.fetch_add(1, Ordering::SeqCst);
            if self.failing {
                return Ok(Response {
                    status: 500,
                    headers: Vec::new(),
                    body: b"{}".to_vec(),
                });
            }
            self.gate.acquire().await.expect("gate").forget();
            self.gamesdb_gets.fetch_add(1, Ordering::SeqCst);
            Ok(FlightHttp::json(json!({
                "id": "r1", "type": "game", "external_id": "1000000001",
                "game": { "visible_in_library": true, "developers": [{ "name": "Dev" }],
                          "genres": [{ "name": { "*": "Indie" } }], "title": { "*": "Alpha" } },
                "title": { "*": "Alpha" }, "summary": { "*": "s" }, "supported_operating_systems": []
            })))
        })
    }
}

fn setup(failing: bool) -> (Quick, GogCtx, Arc<FlightHttp>) {
    let q = quick(None);
    sign_in(&q.ctx);
    let http = FlightHttp::new(failing);
    let ctx = q
        .ctx
        .clone()
        .with_runner(auth_cached_runner(q.trace.clone(), 4))
        .with_http(http.clone());
    (q, ctx, http)
}

fn host() -> RunnerHost {
    RunnerHost::default()
}

async fn until(what: &str, mut ready: impl FnMut() -> bool) {
    let started = Instant::now();
    while !ready() {
        assert!(started.elapsed() < LIMIT, "waited too long for {what}");
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
}

/// What a clear does from another thread: plants a key (a clear of an empty cache changes nothing) and empties both caches.
fn clear_from_another_thread(ctx: &GogCtx) {
    let ctx = ctx.clone();
    std::thread::spawn(move || {
        for which in [GogCache::ApiInfo, GogCache::Library] {
            let view = cache(&ctx, which).expect("the cache opens");
            view.set("planted", Json::Null).expect("planted");
            view.clear().expect("cleared");
        }
    })
    .join()
    .expect("the clearing thread");
}

fn stored_games(ctx: &GogCtx) -> Option<Json> {
    cache(ctx, GogCache::Library).unwrap().get_opt("games")
}

fn logged(q: &Quick, text: &str) -> usize {
    q.recorder
        .lines
        .lock()
        .unwrap()
        .iter()
        .filter(|l| l.text == text)
        .count()
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn callers_that_arrive_while_a_flight_runs_share_it_and_one_after_it_starts_another() {
    let (_q, ctx, http) = setup(false);
    http.gate.add_permits(10);
    let options = RefreshOptions::default();
    let calls = [
        refresh::begin(&ctx, &host(), &options),
        refresh::begin(&ctx, &host(), &options),
        refresh::begin(&ctx, &host(), &options),
    ];
    let mut answers = Vec::new();
    for call in calls {
        answers.push(call.await);
    }
    assert_eq!(answers, vec![RefreshEnd::Done; 3], "one answer, shared");
    assert_eq!(
        http.galaxy_gets.load(Ordering::SeqCst),
        1,
        "one galaxy listing for three callers"
    );
    assert_eq!(http.gamesdb_gets.load(Ordering::SeqCst), 1);

    let again = refresh::begin(&ctx, &host(), &options).await;
    assert_eq!(again, RefreshEnd::Done);
    assert_eq!(
        http.galaxy_gets.load(Ordering::SeqCst),
        2,
        "a call after the flight ended is a new flight"
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_clear_from_another_thread_mid_pass_drops_the_batch_and_runs_another_pass() {
    let (q, ctx, http) = setup(false);
    let flight = refresh::begin(&ctx, &host(), &RefreshOptions::default());
    until("the first gamesdb request", || {
        http.arrived.load(Ordering::SeqCst) >= 1
    })
    .await;
    clear_from_another_thread(&ctx);
    http.gate.add_permits(10);
    assert_eq!(flight.await, RefreshEnd::Done);
    assert_eq!(
        http.galaxy_gets.load(Ordering::SeqCst),
        2,
        "a second pass began from the caches the clear left"
    );
    assert_eq!(
        logged(
            &q,
            "GOG caches were cleared during the library refresh, refreshing again"
        ),
        1
    );
    let games = stored_games(&ctx).expect("the second pass wrote the library");
    assert_eq!(
        games.as_array().map(<[Json]>::len),
        Some(2),
        "the redistributables and Alpha, once"
    );
}

/// 92.1-02: the Rust `gog_clear_cache` op is a clear like any other to the refresh's clear generation (the sign-out's and the Clear Cache
/// button's both reach it over `rustInvoke`): a pass in flight when it lands drops its batch and one more pass runs from what it left.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn gog_clear_cache_mid_pass_is_one_clear_the_refresh_counts() {
    let (q, ctx, http) = setup(false);
    let flight = refresh::begin(&ctx, &host(), &RefreshOptions::default());
    until("the first gamesdb request", || {
        http.arrived.load(Ordering::SeqCst) >= 1
    })
    .await;
    // A clear of an empty cache changes nothing and is not counted, so each cache holds a key first (as `clear_from_another_thread` does).
    for which in [GogCache::ApiInfo, GogCache::Library] {
        cache(&ctx, which)
            .expect("the cache opens")
            .set("planted", Json::Null)
            .expect("planted");
    }
    let clearing = ctx.clone();
    std::thread::spawn(move || clear_cache(&clearing, false).expect("the clear"))
        .join()
        .expect("the clearing thread");
    http.gate.add_permits(10);
    assert_eq!(flight.await, RefreshEnd::Done);
    assert_eq!(
        http.galaxy_gets.load(Ordering::SeqCst),
        2,
        "a second pass began from the caches the op left"
    );
    assert_eq!(
        logged(
            &q,
            "GOG caches were cleared during the library refresh, refreshing again"
        ),
        1,
        "the op was counted as one clear"
    );
    let games = stored_games(&ctx).expect("the second pass wrote the library");
    assert_eq!(games.as_array().map(<[Json]>::len), Some(2));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_clear_in_each_of_three_passes_logs_the_error_and_writes_nothing() {
    let (q, ctx, http) = setup(false);
    let flight = refresh::begin(&ctx, &host(), &RefreshOptions::default());
    for pass in 1..=3 {
        until("a gamesdb request", || {
            http.arrived.load(Ordering::SeqCst) >= pass
        })
        .await;
        clear_from_another_thread(&ctx);
        http.gate.add_permits(1);
    }
    assert_eq!(flight.await, RefreshEnd::Done);
    assert_eq!(
        http.galaxy_gets.load(Ordering::SeqCst),
        3,
        "at most three passes"
    );
    assert_eq!(
        logged(
            &q,
            "GOG caches were cleared during each of 3 library refresh passes, leaving them empty"
        ),
        1
    );
    assert_eq!(logged(&q, "Saved games data"), 0, "nothing was saved");
    assert!(
        stored_games(&ctx).is_none(),
        "the library cache is as the clear left it"
    );
    assert!(cache(&ctx, GogCache::ApiInfo).unwrap().entries().is_empty());
}

fn cache_bytes(ctx: &GogCtx, name: &str) -> Option<Vec<u8>> {
    std::fs::read(
        ctx.launch
            .engine
            .paths
            .user_data
            .join("store_cache")
            .join(format!("{name}.json")),
    )
    .ok()
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_cancel_during_a_held_fetch_writes_nothing_and_releases_the_exit_inside_the_budget() {
    let (_q, ctx, http) = setup(false);
    cache(&ctx, GogCache::Library)
        .unwrap()
        .set("games", Json::Arr(Vec::new()))
        .unwrap();
    let before = (
        cache_bytes(&ctx, "gog_library"),
        cache_bytes(&ctx, "gog_api_info"),
    );
    let flight = refresh::begin(&ctx, &host(), &RefreshOptions::default());
    until("the held gamesdb request", || {
        http.arrived.load(Ordering::SeqCst) >= 1
    })
    .await;

    let shutdown = ctx.shutdown().clone();
    let started = Instant::now();
    let held =
        tokio::task::spawn_blocking(move || shutdown.drain(ExitBudget::DEFAULT.drain_budget()))
            .await
            .unwrap();
    assert_eq!(flight.await, RefreshEnd::Cancelled);
    assert!(held.is_empty(), "nothing still held: {held:?}");
    assert!(started.elapsed() < ExitBudget::DEFAULT.drain_budget());
    assert_eq!(
        (
            cache_bytes(&ctx, "gog_library"),
            cache_bytes(&ctx, "gog_api_info")
        ),
        before,
        "neither cache file was written"
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_cancel_during_a_retry_sleep_writes_nothing_and_releases_the_exit_inside_the_budget() {
    let (q, ctx, http) = setup(true);
    let asleep = Arc::new(Notify::new());
    let waker = asleep.clone();
    ctx.library().observe(Arc::new(move |event| {
        if matches!(event, LibraryEvent::Sleep(_)) {
            waker.notify_one();
        }
    }));
    let flight = refresh::begin(&ctx, &host(), &RefreshOptions::default());
    tokio::time::timeout(LIMIT, asleep.notified())
        .await
        .expect("the first retry sleep");
    let shutdown = ctx.shutdown().clone();
    let started = Instant::now();
    let held =
        tokio::task::spawn_blocking(move || shutdown.drain(ExitBudget::DEFAULT.drain_budget()))
            .await
            .unwrap();
    assert_eq!(flight.await, RefreshEnd::Cancelled);
    assert!(held.is_empty(), "nothing still held: {held:?}");
    assert!(
        started.elapsed() < ExitBudget::DEFAULT.drain_budget(),
        "the sleep did not run its two seconds out"
    );
    assert_eq!(
        http.arrived.load(Ordering::SeqCst),
        1,
        "no second try was made"
    );
    assert!(
        cache_bytes(&ctx, "gog_api_info").is_none(),
        "nothing was written"
    );
    assert_eq!(logged(&q, "Saved games data"), 0);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_flight_asked_for_after_shutdown_began_is_cancelled_without_a_request() {
    let (_q, ctx, http) = setup(false);
    let shutdown = ctx.shutdown().clone();
    tokio::task::spawn_blocking(move || shutdown.drain(Duration::from_millis(50)))
        .await
        .unwrap();
    let end = refresh::begin(&ctx, &host(), &RefreshOptions::default()).await;
    assert_eq!(end, RefreshEnd::Cancelled);
    assert_eq!(http.galaxy_gets.load(Ordering::SeqCst), 0);
}
