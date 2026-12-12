//! The tracer of 92-20 (D-17): a presence set arms the five-minute keep-alive, a tick posts once at +300 s of paused time, the
//! shutdown token stops it holding nothing, and the quit-time delete answers within its bound over an endpoint that never
//! answers. Every GOG answer is a double (`Http`), the clock is tokio's paused one, and no log line, error or answer carries the
//! planted token (T-92-104).

#[allow(dead_code)]
mod common;

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use common::{RecordingLog, Rig};
use gamelib_core::shutdown::Shutdown;
use gamelib_gog::auth::credentials;
use gamelib_gog::ctx::GogCtx;
use gamelib_gog::http::{Http, HttpError, HttpFuture, Method, Request, Response};
use gamelib_gog::parse::output::{login, Login};
use gamelib_gog::presence::{self, KEEP_ALIVE_PERIOD};
use gamelib_gog::stores::{store, GogStore};
use gamelib_launch::runner::call_runner::RunnerHost;
use gamelib_store::json::Json;
use serde_json::Value;

const TOKEN: &str = "tok-PLANTED-20";

#[derive(Clone, Copy)]
enum Answer {
    Status(u16),
    Network,
    Never,
}

/// A presence endpoint: counts what it is sent and answers as it is told.
struct Presence {
    answer: Mutex<Answer>,
    posts: AtomicUsize,
    deletes: AtomicUsize,
    bodies: Mutex<Vec<String>>,
}

impl Presence {
    fn new(answer: Answer) -> Arc<Presence> {
        Arc::new(Presence {
            answer: Mutex::new(answer),
            posts: AtomicUsize::new(0),
            deletes: AtomicUsize::new(0),
            bodies: Mutex::new(Vec::new()),
        })
    }

    fn answer_with(&self, answer: Answer) {
        *self.answer.lock().unwrap() = answer;
    }

    fn posts(&self) -> usize {
        self.posts.load(Ordering::SeqCst)
    }

    fn deletes(&self) -> usize {
        self.deletes.load(Ordering::SeqCst)
    }
}

impl Http for Presence {
    fn send(&self, request: Request) -> HttpFuture<'_> {
        Box::pin(async move {
            match request.method {
                Method::Post => {
                    self.posts.fetch_add(1, Ordering::SeqCst);
                }
                Method::Delete => {
                    self.deletes.fetch_add(1, Ordering::SeqCst);
                }
                _ => {}
            }
            if let Some(body) = &request.body {
                self.bodies
                    .lock()
                    .unwrap()
                    .push(String::from_utf8_lossy(body).into_owned());
            }
            let answer = *self.answer.lock().unwrap();
            match answer {
                Answer::Status(status) => Ok(Response {
                    status,
                    headers: Vec::new(),
                    body: Vec::new(),
                }),
                Answer::Network => Err(HttpError::Network(format!(
                    "connect ECONNREFUSED oracle.invalid:443 {TOKEN}"
                ))),
                Answer::Never => std::future::pending().await,
            }
        })
    }
}

/// A signed-in context whose credentials hold the planted token, over the endpoint double.
fn signed_in(rig: &Rig, endpoint: &Arc<Presence>) -> GogCtx {
    let ctx = rig.ctx.clone().with_http(endpoint.clone());
    store(&ctx, GogStore::Config)
        .unwrap()
        .set("isLoggedIn", Json::Bool(true))
        .unwrap();
    let Login::Accepted(data) = login(&format!(
        r#"{{"access_token": "{TOKEN}", "refresh_token": "r", "user_id": "user-20", "expires_in": 3600}}"#
    )) else {
        panic!("the login text is accepted");
    };
    credentials::seed_from_login(&ctx, &data);
    ctx
}

/// Lets every task that is ready run (a spawned keep-alive, a request that answers at once).
async fn settle() {
    for _ in 0..40 {
        tokio::task::yield_now().await;
    }
}

async fn advance(by: Duration) {
    tokio::time::advance(by).await;
    settle().await;
}

fn held(shutdown: &Shutdown) -> Vec<&'static str> {
    shutdown.drain(Duration::from_millis(1))
}

#[tokio::test(start_paused = true)]
async fn a_set_arms_one_keep_alive_that_ticks_at_300_seconds_and_stops_on_the_token() {
    let shutdown = Shutdown::new();
    let rig = Rig::with_shutdown(shutdown.clone());
    let endpoint = Presence::new(Answer::Status(204));
    let ctx = signed_in(&rig, &endpoint);
    let host = RunnerHost::default();

    presence::set_presence(&ctx, &host).await;
    settle().await;
    assert_eq!(endpoint.posts(), 1, "the set posts once");
    assert!(ctx.presence().keep_alive_armed());
    let first: Value = serde_json::from_str(&endpoint.bodies.lock().unwrap()[0]).unwrap();
    assert_eq!(first["application_type"], "GameLib");
    assert_eq!(first["force_update"], false);
    assert_eq!(first["presence"], "online");
    assert!(first.get("game_id").is_none(), "no game, no game_id");

    advance(KEEP_ALIVE_PERIOD - Duration::from_millis(1)).await;
    assert_eq!(endpoint.posts(), 1, "+299_999 ms posts nothing");
    advance(Duration::from_millis(1)).await;
    assert_eq!(endpoint.posts(), 2, "+1 ms posts once");

    // A second set posts, and arms no second task: the next tick adds exactly one.
    presence::set_presence(&ctx, &host).await;
    settle().await;
    assert_eq!(endpoint.posts(), 3);
    advance(KEEP_ALIVE_PERIOD).await;
    assert_eq!(endpoint.posts(), 4, "one task ticks, not two");

    // The token stops the task: nothing is posted afterwards and nothing is held.
    let posts_before_cancel = endpoint.posts();
    shutdown.token().cancel();
    settle().await;
    advance(Duration::from_secs(600)).await;
    let after_cancel = endpoint.posts() - posts_before_cancel;
    assert_eq!(after_cancel, 0, "+600 s after the token posts nothing");
    assert!(held(&shutdown).is_empty(), "the drain names nothing");

    // The quit delete is exit work: the token has fired and it still goes out, within its bound.
    let started = tokio::time::Instant::now();
    assert!(!presence::quit_drain(&ctx, &host, Duration::from_secs(3)).await);
    assert_eq!(endpoint.deletes(), 1, "one DELETE after a 204");
    assert!(started.elapsed() < Duration::from_secs(3));
    endpoint.answer_with(Answer::Never);
    let started = tokio::time::Instant::now();
    let overran = presence::quit_drain(&ctx, &host, Duration::from_millis(3500)).await;
    assert!(overran, "an endpoint that never answers overruns the bound");
    assert_eq!(started.elapsed(), Duration::from_millis(3500));
    println!(
        "tracer presence posts={} after-cancel={} drain-overran={}",
        2, after_cancel, overran
    );
}

#[tokio::test(start_paused = true)]
async fn a_tick_holds_the_registrant_only_while_its_post_runs_and_the_token_ends_it() {
    let shutdown = Shutdown::new();
    let rig = Rig::with_shutdown(shutdown.clone());
    let endpoint = Presence::new(Answer::Status(204));
    let ctx = signed_in(&rig, &endpoint);
    let host = RunnerHost::default();

    presence::set_presence(&ctx, &host).await;
    settle().await;
    // Between ticks the task holds nothing; the registrant list is read through a second handle on the same registry.
    endpoint.answer_with(Answer::Never);
    advance(KEEP_ALIVE_PERIOD).await;
    assert_eq!(endpoint.posts(), 2, "the tick is in its POST");
    // `drain` fires the token and names what is held at its deadline: the tick's registrant, until the task drops it.
    let names = held(&shutdown);
    assert_eq!(names, vec!["gog-presence"]);
    settle().await;
    assert!(
        held(&shutdown).is_empty(),
        "the token dropped the POST and its registrant"
    );
}

#[tokio::test(start_paused = true)]
async fn a_delete_stops_the_keep_alive_and_a_later_set_arms_a_new_one() {
    let rig = Rig::new();
    let endpoint = Presence::new(Answer::Status(204));
    let ctx = signed_in(&rig, &endpoint);
    let host = RunnerHost::default();

    presence::set_presence(&ctx, &host).await;
    presence::delete_presence(&ctx, &host, false).await;
    settle().await;
    assert!(!ctx.presence().keep_alive_armed());
    advance(KEEP_ALIVE_PERIOD * 2).await;
    assert_eq!(endpoint.posts(), 1, "a deleted presence ticks no more");
    presence::set_presence(&ctx, &host).await;
    settle().await;
    advance(KEEP_ALIVE_PERIOD).await;
    assert_eq!(
        endpoint.posts(),
        3,
        "the re-armed task ticks once at +300 s"
    );
}

#[tokio::test(start_paused = true)]
async fn no_log_error_or_answer_carries_the_token_or_the_endpoint() {
    let (rig, log): (Rig, Arc<RecordingLog>) = Rig::logged();
    let endpoint = Presence::new(Answer::Status(500));
    let ctx = signed_in(&rig, &endpoint);
    let host = RunnerHost::default();

    presence::set_presence(&ctx, &host).await;
    endpoint.answer_with(Answer::Network);
    presence::set_presence(&ctx, &host).await;
    presence::delete_presence(&ctx, &host, false).await;
    endpoint.answer_with(Answer::Never);
    let overran = presence::quit_drain(&ctx, &host, Duration::from_millis(50)).await;
    assert!(overran);
    let answers = [
        gamelib_gog::dispatch(
            "gog_presence_set",
            &[
                serde_json::json!("not a plain name!"),
                serde_json::json!({}),
            ],
            &ctx,
        )
        .await,
        gamelib_gog::dispatch(
            "gog_presence_delete",
            &[serde_json::json!("not a bool"), serde_json::json!({})],
            &ctx,
        )
        .await,
        gamelib_gog::dispatch(
            "gog_presence_setting_changed",
            &[serde_json::json!(TOKEN)],
            &ctx,
        )
        .await,
    ];
    for answer in &answers {
        let text = format!("{answer:?}");
        assert!(!text.contains(TOKEN), "{text}");
        assert!(
            answer
                .as_ref()
                .err()
                .is_some_and(|e| e.ends_with(":bad-args")),
            "{answer:?}"
        );
    }
    let lines = log.all();
    assert!(!lines.is_empty());
    for line in &lines {
        for secret in [
            TOKEN,
            "user-20",
            "oracle.invalid",
            "presence.gog.com",
            "443",
        ] {
            assert!(!line.contains(secret), "{line}");
        }
    }
    assert!(lines
        .iter()
        .any(|l| l.contains("Failed to set gog presence Request failed with status code 500")));
    assert!(lines
        .iter()
        .any(|l| l.contains("Failed to set gog presence Network Error")));
}
