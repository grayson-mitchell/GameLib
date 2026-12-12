//! `gog_logout` paths no recording reaches (92-17, D-17, D-20, T-92-84, T-92-87): a shutdown during a held cookie census, a
//! sign-out with no UI, the op's own answers, and a sign-out whose cleanup meets a step that cannot finish.
//!
//! The window is a test double that never answers (a held census) or answers a full jar; nothing here spawns a process, so
//! the file needs no stub binary. Each case builds its own `Shutdown`: a cancelled token cannot be reset, so the exit-drain
//! cases never share one.
#![cfg(feature = "harness")]

#[allow(dead_code)]
mod common;

use std::sync::{Arc, Mutex};

use common::*;
use gamelib_core::clock::SystemClock;
use gamelib_core::login_window::{
    CookieRead, LoginFuture, LoginWindow, LoginWindowError, NavEvent, StorageClearReport,
};
use gamelib_core::shutdown::{ExitBudget, Shutdown};
use gamelib_engine::ctx::{EngineCtx, EnginePaths, Platform as EnginePlatform};
use gamelib_engine::testing::{RecordingUi, UiEvent};
use gamelib_gog::auth::credentials;
use gamelib_gog::auth::logout::{logout, LogoutError, COOKIE_CLEAR_NO_WINDOW_LABEL};
use gamelib_gog::ctx::{GogCtx, GogPaths, Platform};
use gamelib_gog::dispatch;
use gamelib_gog::parse::output as parsed;
use gamelib_gog::stores::{cache, store, GogCache, GogStore};
use gamelib_info::ctx::{InfoCtx, InfoPaths, Platform as InfoPlatform};
use gamelib_info::http::ReqwestHttp;
use gamelib_knownfix::ctx::KnownFixCtx;
use gamelib_launch::ctx::LaunchCtx;
use gamelib_launch::runner::stream::LaunchLogSink;
use gamelib_store::host::StoreHost;
use gamelib_store::json::Json;
use gamelib_testutil::FakeHome;
use gamelib_wine::ctx::WineCtx;
use serde_json::{json, Value};
use tokio::sync::Notify;

/// A window whose calls are recorded and whose census is either held for ever or a full jar.
struct Window {
    hold_census: Option<Arc<Notify>>,
    calls: Mutex<Vec<String>>,
}

impl Window {
    fn full_jar() -> Arc<Window> {
        Arc::new(Window {
            hold_census: None,
            calls: Mutex::new(Vec::new()),
        })
    }

    fn held(reached: Arc<Notify>) -> Arc<Window> {
        Arc::new(Window {
            hold_census: Some(reached),
            calls: Mutex::new(Vec::new()),
        })
    }

    fn calls(&self) -> Vec<String> {
        self.calls.lock().unwrap().clone()
    }

    fn note(&self, what: &str) {
        self.calls.lock().unwrap().push(what.to_string());
    }
}

fn unsupported<T: Send + 'static>() -> LoginFuture<T> {
    Box::pin(async { Err(LoginWindowError("failed")) })
}

impl LoginWindow for Window {
    fn open(&self, _url: String, _visible: bool, _user_agent: String) -> LoginFuture<String> {
        self.note("open");
        unsupported()
    }

    fn cookies(
        &self,
        _label: String,
        _host: String,
        _names: Vec<String>,
    ) -> LoginFuture<CookieRead> {
        self.note("cookies");
        unsupported()
    }

    fn cookies_for_domain(
        &self,
        label: String,
        _domain: String,
        _names: Vec<String>,
    ) -> LoginFuture<CookieRead> {
        assert_eq!(label, COOKIE_CLEAR_NO_WINDOW_LABEL);
        self.note("cookiesForDomain");
        match &self.hold_census {
            Some(reached) => {
                reached.notify_one();
                Box::pin(std::future::pending())
            }
            None => Box::pin(async {
                Ok(CookieRead {
                    total: 3,
                    matched: Vec::new(),
                })
            }),
        }
    }

    fn take_events(&self, _label: String) -> LoginFuture<Vec<NavEvent>> {
        self.note("takeEvents");
        unsupported()
    }

    fn close(&self, _label: String) -> LoginFuture<bool> {
        self.note("close");
        unsupported()
    }

    fn clear_cookies(&self, label: String, _domain: String) -> LoginFuture<u64> {
        assert_eq!(label, COOKIE_CLEAR_NO_WINDOW_LABEL);
        self.note("clearCookies");
        Box::pin(async { Ok(3) })
    }

    fn clear_storage(
        &self,
        _origin: String,
        _user_agent: String,
    ) -> LoginFuture<StorageClearReport> {
        self.note("clearStorage");
        unsupported()
    }
}

/// A macOS GOG context over a fake profile, with the shell's UI recorded (or none) and a window installed (or none).
struct Env {
    _home: FakeHome,
    ctx: GogCtx,
    ui: Arc<RecordingUi>,
    shutdown: Shutdown,
}

fn env(with_ui: bool, window: Option<Arc<Window>>) -> Env {
    let home = FakeHome::new("gog-logout-paths-");
    let root = home.root().to_path_buf();
    let shutdown = Shutdown::new();
    let ui = Arc::new(RecordingUi::new());
    let mut engine = EngineCtx::new(
        Arc::new(StoreHost::new()),
        Arc::new(SystemClock),
        EnginePlatform::Mac,
        EnginePaths {
            app_folder: root.clone(),
            user_data: root.clone(),
            tools_path: root.join("tools"),
            user_home: root.join("home"),
            temp: root.join("temp"),
        },
        shutdown.clone(),
    )
    .with_fetch(Arc::new(StatusPageUp))
    .with_online(true);
    if with_ui {
        engine = engine.with_ui(ui.clone());
    }
    let engine = Arc::new(engine);
    let knownfix = Arc::new(KnownFixCtx::new(
        engine.clone(),
        None,
        "https://relay.test",
        "1.2.3",
    ));
    let wine = Arc::new(WineCtx::new(engine.clone(), root.join("runtimes")));
    let info = Arc::new(InfoCtx::new(
        Arc::new(StoreHost::new()),
        Arc::new(SystemClock),
        InfoPlatform::Mac,
        InfoPaths {
            app_folder: root.clone(),
            user_data: root.clone(),
            temp: root.join("temp"),
            public_dir: None,
        },
        "0.11.0".to_string(),
        shutdown.clone(),
        Arc::new(ReqwestHttp::new()),
    ));
    let sink: Arc<dyn LaunchLogSink> = Arc::new(RecordingLog::default());
    let launch = Arc::new(LaunchCtx::new(engine, knownfix, wine, info).with_log_sink(sink));
    let mut ctx = GogCtx::new(
        launch,
        GogPaths::derive(&root, &root, &root.join("tools")),
        Platform::Mac,
    );
    if let Some(window) = window {
        ctx = ctx.with_login_window(window);
    }
    Env {
        _home: home,
        ctx,
        ui,
        shutdown,
    }
}

/// A signed-in profile: the account, the expiry flag, auth.json, a cache entry and a fresh credential cache.
fn sign_in(env: &Env) {
    let ctx = &env.ctx;
    let config = store(ctx, GogStore::Config).unwrap();
    config.set("isLoggedIn", Json::Bool(true)).unwrap();
    config.set("expired", Json::Bool(true)).unwrap();
    config
        .set("userData", Json::from(json!({ "userId": "1" })))
        .unwrap();
    std::fs::create_dir_all(ctx.paths.auth_json.parent().unwrap()).unwrap();
    std::fs::write(&ctx.paths.auth_json, br#"{"placeholder":true}"#).unwrap();
    cache(ctx, GogCache::ApiInfo)
        .unwrap()
        .set("seeded", Json::from(json!({})))
        .unwrap();
    let fresh = parsed::credentials(
        r#"{"access_token": "tok-PLANTED-18", "expires_in": 3600, "user_id": "1"}"#,
    )
    .unwrap();
    credentials::seed_from_login(ctx, &fresh);
    assert!(credentials::is_fresh(ctx));
}

fn signed_out_frames(env: &Env) -> usize {
    env.ui
        .events()
        .iter()
        .filter(|event| {
            matches!(event, UiEvent::SendToSidecar { channel, args }
                if channel == "gogSignInChanged" && args == &[json!({ "kind": "signedOut" })])
        })
        .count()
}

/// Everything a sign-out clears is gone: auth.json, the config store, the cache, the credential cache.
fn assert_signed_out(env: &Env) {
    let ctx = &env.ctx;
    assert!(!ctx.paths.auth_json.exists(), "auth.json");
    assert!(store(ctx, GogStore::Config).unwrap().snapshot().is_empty());
    assert!(cache(ctx, GogCache::ApiInfo).unwrap().entries().is_empty());
    assert!(!credentials::is_fresh(ctx));
}

/// D-17, T-92-87: the exit begins while the cookie census is held. The credential side had already run, the sign-out
/// answers `gog_logout:cancelled`, the `signedOut` frame was sent, and the exit drain finds no registrant held.
#[tokio::test]
async fn a_cancel_during_a_held_census_answers_cancelled_with_the_credentials_gone() {
    let reached = Arc::new(Notify::new());
    let window = Window::held(reached.clone());
    let env = env(true, Some(window.clone()));
    sign_in(&env);

    let ctx = env.ctx.clone();
    let run = tokio::spawn(async move { logout(&ctx).await });
    reached.notified().await;
    // The census is pending, so everything the credential side does has been done.
    assert_signed_out(&env);
    assert_eq!(window.calls(), ["cookiesForDomain"]);

    let shutdown = env.shutdown.clone();
    let still_held =
        tokio::task::spawn_blocking(move || shutdown.drain(ExitBudget::DEFAULT.drain_budget()))
            .await
            .unwrap();

    assert_eq!(run.await.unwrap(), Err(LogoutError::Cancelled));
    assert_eq!(LogoutError::Cancelled.text(), "gog_logout:cancelled");
    assert!(still_held.is_empty(), "{still_held:?}");
    assert_signed_out(&env);
    assert_eq!(signed_out_frames(&env), 1);
    assert_eq!(
        window.calls(),
        ["cookiesForDomain"],
        "no clear is made once the exit began"
    );
}

/// The same exit through the op: the guard answers `gog_logout:shutdown` and drops its wait, but the sign-out runs in a task
/// of its own with its own registrant, so the credential side is done and the drain waits for it.
#[tokio::test]
async fn the_op_leaves_the_sign_out_to_finish_when_the_exit_drops_its_wait() {
    let reached = Arc::new(Notify::new());
    let env = env(true, Some(Window::held(reached.clone())));
    sign_in(&env);

    let ctx = env.ctx.clone();
    let op = tokio::spawn(async move { dispatch("gog_logout", &[], &ctx).await });
    reached.notified().await;
    let shutdown = env.shutdown.clone();
    let still_held =
        tokio::task::spawn_blocking(move || shutdown.drain(ExitBudget::DEFAULT.drain_budget()))
            .await
            .unwrap();

    assert_eq!(op.await.unwrap(), Err("gog_logout:shutdown".to_string()));
    assert!(still_held.is_empty(), "{still_held:?}");
    assert_signed_out(&env);
    assert_eq!(signed_out_frames(&env), 1);
}

/// With no UI (the CLI) a sign-out still clears everything and sends nothing.
#[tokio::test]
async fn a_logout_with_no_ui_still_clears() {
    let window = Window::full_jar();
    let env = env(false, Some(window.clone()));
    sign_in(&env);

    assert_eq!(logout(&env.ctx).await, Ok(()));

    assert_signed_out(&env);
    assert!(env.ui.events().is_empty());
    assert_eq!(window.calls(), ["cookiesForDomain", "clearCookies"]);
}

/// The op answers `null` for a clean sign-out, takes no arguments, and a repeat is as clean as the first.
#[tokio::test]
async fn the_op_answers_null_and_takes_no_arguments() {
    let env = env(true, Some(Window::full_jar()));
    sign_in(&env);

    assert_eq!(dispatch("gog_logout", &[], &env.ctx).await, Ok(Value::Null));
    assert_signed_out(&env);
    assert_eq!(
        dispatch("gog_logout", &[json!("x")], &env.ctx).await,
        Err("gog_logout:bad-args".to_string())
    );
    assert_eq!(dispatch("gog_logout", &[], &env.ctx).await, Ok(Value::Null));
}
