//! 92-34 (WR-02): the playtime queue loses no session to a drain that is posting, and two drains in one process post each
//! queued session once. Every GOG answer is a double (`Endpoint`); a test holds a POST open to put a second operation inside
//! the drain's window, and releases it with the status it wants the drain to see.

#[allow(dead_code)]
mod common;

use std::collections::VecDeque;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use common::Rig;
use gamelib_gog::auth::credentials;
use gamelib_gog::ctx::GogCtx;
use gamelib_gog::http::{Http, HttpFuture, Method, Request, Response};
use gamelib_gog::parse::output::{login, Login};
use gamelib_gog::playtime::{self, DrainEnd};
use gamelib_gog::stores::{cache, store, GogCache, GogStore};
use gamelib_launch::runner::call_runner::RunnerHost;
use gamelib_store::json::Json;
use serde_json::json;
use tokio::sync::{oneshot, Notify};

const GALAXY: &str = "galaxy-34";
const APP_A: &str = "1000000001";
const APP_B: &str = "1000000002";

/// What the endpoint does with the next POST.
enum Answer {
    /// Answers at once with the status.
    Status(u16),
    /// Waits for the test, then answers with the status it sends.
    Hold(oneshot::Receiver<u16>),
    /// Never answers.
    Never,
}

/// The sessions endpoint: scripted answers in order (`default` once they run out), a count of POSTs, a signal for each POST that
/// arrives and the app name of each.
struct Endpoint {
    script: Mutex<VecDeque<Answer>>,
    default: u16,
    posts: AtomicUsize,
    arrived: Notify,
    apps: Mutex<Vec<String>>,
}

impl Endpoint {
    fn new(default: u16, script: Vec<Answer>) -> Arc<Endpoint> {
        Arc::new(Endpoint {
            script: Mutex::new(script.into()),
            default,
            posts: AtomicUsize::new(0),
            arrived: Notify::new(),
            apps: Mutex::new(Vec::new()),
        })
    }

    fn posts(&self) -> usize {
        self.posts.load(Ordering::SeqCst)
    }

    fn apps(&self) -> Vec<String> {
        self.apps.lock().unwrap().clone()
    }
}

impl Http for Endpoint {
    fn send(&self, request: Request) -> HttpFuture<'_> {
        Box::pin(async move {
            if request.method == Method::Post {
                self.posts.fetch_add(1, Ordering::SeqCst);
                // `.../games/<app>/users/<galaxy>/sessions`
                let app = request
                    .url
                    .split("/games/")
                    .nth(1)
                    .and_then(|rest| rest.split('/').next())
                    .unwrap_or_default()
                    .to_string();
                self.apps.lock().unwrap().push(app);
            }
            let answer = self.script.lock().unwrap().pop_front();
            self.arrived.notify_one();
            let status = match answer {
                Some(Answer::Status(status)) => status,
                Some(Answer::Hold(release)) => release.await.unwrap_or(500),
                Some(Answer::Never) => std::future::pending().await,
                None => self.default,
            };
            Ok(Response {
                status,
                headers: Vec::new(),
                body: Vec::new(),
            })
        })
    }
}

fn session(app: &str, minutes: i64) -> Json {
    Json::from(json!({ "session_date": 1_796_990_400_i64, "time": minutes, "appName": app }))
}

/// A signed-in, online context over the endpoint, with `queued` in the user's playtime queue.
fn rig(endpoint: &Arc<Endpoint>, queued: Vec<Json>) -> (Rig, GogCtx) {
    let rig = Rig::new();
    let ctx = rig.ctx.clone().with_http(endpoint.clone());
    let config = store(&ctx, GogStore::Config).unwrap();
    config.set("isLoggedIn", Json::Bool(true)).unwrap();
    config
        .set(
            "userData",
            Json::from(json!({ "userId": "u", "username": "n", "galaxyUserId": GALAXY })),
        )
        .unwrap();
    let Login::Accepted(data) = login(
        r#"{"access_token": "tok-34", "refresh_token": "r", "user_id": "u", "expires_in": 3600}"#,
    ) else {
        panic!("the login text is accepted");
    };
    credentials::seed_from_login(&ctx, &data);
    set_queue(&ctx, queued);
    (rig, ctx)
}

fn set_queue(ctx: &GogCtx, items: Vec<Json>) {
    cache(ctx, GogCache::PlaytimeSyncQueue)
        .unwrap()
        .set(GALAXY, Json::Arr(items))
        .unwrap();
}

/// The queue as stored: the `(appName, time)` of each entry, in order.
fn queue_of(ctx: &GogCtx) -> Vec<(String, i64)> {
    let queue = cache(ctx, GogCache::PlaytimeSyncQueue).unwrap();
    let items = queue
        .entries()
        .into_iter()
        .find_map(|(key, value)| (key == GALAXY).then_some(value));
    let Some(Json::Arr(items)) = items else {
        return Vec::new();
    };
    items
        .iter()
        .map(|item| {
            (
                item.get("appName")
                    .and_then(Json::as_str)
                    .unwrap_or_default()
                    .to_string(),
                item.get("time")
                    .map(Json::to_value)
                    .and_then(|v| v.as_i64())
                    .unwrap_or_default(),
            )
        })
        .collect()
}

fn lock_present(ctx: &GogCtx) -> bool {
    cache(ctx, GogCache::PlaytimeSyncQueue)
        .unwrap()
        .get_opt("lock")
        .is_some()
}

/// Runs a drain on `ctx`, and while its first POST is held plays a session of `APP_B` through `update_gog_playtime` (its own POST
/// answers 500, so the session is queued), then lets the held POST answer `status`. Returns how the drain ended.
async fn drain_with_late_session(
    ctx: &GogCtx,
    endpoint: &Arc<Endpoint>,
    release: oneshot::Sender<u16>,
    status: u16,
) -> DrainEnd {
    let host = RunnerHost::default();
    let driver = async {
        endpoint.arrived.notified().await;
        playtime::update_gog_playtime(
            ctx,
            &host,
            APP_B,
            "2026-12-11T13:00:00.000Z",
            "2026-12-11T13:07:00.000Z",
        )
        .await
        .unwrap();
        release.send(status).unwrap();
    };
    let (end, ()) = tokio::join!(playtime::drain(ctx, &host), driver);
    end
}

#[tokio::test]
async fn a_session_queued_while_a_drain_posts_survives_a_post_that_succeeds() {
    let (release, held) = oneshot::channel();
    // The drain's POST for A is held; B's own POST (made by `update_gog_playtime` inside the drain's window) answers 500.
    let endpoint = Endpoint::new(500, vec![Answer::Hold(held), Answer::Status(500)]);
    let (_rig, ctx) = rig(&endpoint, vec![session(APP_A, 5)]);

    let end = drain_with_late_session(&ctx, &endpoint, release, 201).await;

    assert_eq!(end, DrainEnd::Finished);
    assert_eq!(endpoint.apps(), vec![APP_A, APP_B], "A then B were posted");
    assert_eq!(
        queue_of(&ctx),
        vec![(APP_B.to_string(), 7)],
        "A was posted and is gone, B was queued during the drain and is kept"
    );
    assert!(!lock_present(&ctx), "the drain released its lock");
    println!(
        "tracer drain keeps late session: queue={:?}",
        queue_of(&ctx)
    );
}

#[tokio::test]
async fn a_session_queued_while_a_drain_posts_follows_the_one_whose_post_failed() {
    let (release, held) = oneshot::channel();
    let endpoint = Endpoint::new(500, vec![Answer::Hold(held), Answer::Status(500)]);
    let (_rig, ctx) = rig(&endpoint, vec![session(APP_A, 5)]);

    let end = drain_with_late_session(&ctx, &endpoint, release, 500).await;

    assert_eq!(end, DrainEnd::Finished);
    assert_eq!(
        queue_of(&ctx),
        vec![(APP_A.to_string(), 5), (APP_B.to_string(), 7)],
        "the failed session first, then the one queued during the drain"
    );
}

#[tokio::test]
async fn two_equal_sessions_are_not_merged_when_one_is_late() {
    // Queue [B7]; while it posts (500) a second session of the same value is queued: the queue holds both, not one.
    let (release, held) = oneshot::channel();
    let endpoint = Endpoint::new(500, vec![Answer::Hold(held), Answer::Status(500)]);
    let (_rig, ctx) = rig(&endpoint, vec![session(APP_B, 7)]);

    let end = drain_with_late_session(&ctx, &endpoint, release, 500).await;

    assert_eq!(end, DrainEnd::Finished);
    assert_eq!(
        queue_of(&ctx),
        vec![(APP_B.to_string(), 7), (APP_B.to_string(), 7)],
        "a late session equal in value to a failed one is its own entry"
    );
}

/// Two drains started together on one context, from two worker threads released at the same instant, many times over: the
/// session in the queue is posted once and one drain answers `Skipped`. The persisted `lock` alone is check-then-act across two
/// cache operations (WR-02), so before the in-process guard a round could post twice.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn two_drains_started_at_once_post_each_session_once() {
    const ROUNDS: usize = 200;
    let endpoint = Endpoint::new(201, Vec::new());
    let (_rig, ctx) = rig(&endpoint, Vec::new());
    let mut double_posted = 0;
    for round in 0..ROUNDS {
        set_queue(&ctx, vec![session(APP_A, 5)]);
        let posts_before = endpoint.posts();
        let gate = Arc::new(tokio::sync::Barrier::new(2));
        let spawn_drain = || {
            let (ctx, gate) = (ctx.clone(), gate.clone());
            tokio::spawn(async move {
                gate.wait().await;
                playtime::drain(&ctx, &RunnerHost::default()).await
            })
        };
        let (first, second) = (spawn_drain(), spawn_drain());
        let mut ends = [first.await.unwrap(), second.await.unwrap()];
        ends.sort_by_key(|end| format!("{end:?}"));
        let posted = endpoint.posts() - posts_before;
        if posted != 1 {
            double_posted += 1;
        }
        if posted == 1 {
            assert_eq!(
                ends,
                [DrainEnd::Finished, DrainEnd::Skipped],
                "round {round}"
            );
        }
    }
    println!("tracer single flight: {ROUNDS} rounds, {double_posted} posted twice");
    assert_eq!(double_posted, 0, "a session was posted by both drains");
}

/// The drain's future dropped while its POST is in flight releases the in-process guard and the persisted lock: the next drain
/// posts the session.
#[tokio::test]
async fn a_drain_dropped_mid_post_releases_the_guard() {
    let endpoint = Endpoint::new(201, vec![Answer::Never]);
    let (_rig, ctx) = rig(&endpoint, vec![session(APP_A, 5)]);
    let host = RunnerHost::default();

    tokio::select! {
        _ = playtime::drain(&ctx, &host) => panic!("the first POST never answers"),
        () = endpoint.arrived.notified() => {}
    }
    assert_eq!(endpoint.posts(), 1);
    assert!(
        !lock_present(&ctx),
        "the dropped drain released the persisted lock"
    );

    assert_eq!(playtime::drain(&ctx, &host).await, DrainEnd::Finished);
    assert_eq!(endpoint.posts(), 2, "the next drain posted the session");
    assert!(queue_of(&ctx).is_empty());
}

/// The persisted `lock` still blocks a drain and is written and removed around a run (crash detection, `clear_stranded_lock`).
#[tokio::test]
async fn the_persisted_lock_is_written_during_a_drain_and_removed_after() {
    let (release, held) = oneshot::channel();
    let endpoint = Endpoint::new(201, vec![Answer::Hold(held)]);
    let (_rig, ctx) = rig(&endpoint, vec![session(APP_A, 5)]);
    let host = RunnerHost::default();

    let driver = async {
        endpoint.arrived.notified().await;
        assert!(
            lock_present(&ctx),
            "the lock entry is written while the drain posts"
        );
        assert_eq!(
            playtime::drain(&ctx, &host).await,
            DrainEnd::Skipped,
            "a second drain started during the first is skipped"
        );
        release.send(201).unwrap();
    };
    let (end, ()) = tokio::join!(playtime::drain(&ctx, &host), driver);
    assert_eq!(end, DrainEnd::Finished);
    assert!(!lock_present(&ctx), "the lock entry is removed after");
    assert_eq!(endpoint.posts(), 1);
}
