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
    CookieRead, LoginCookie, LoginFuture, LoginWindow, LoginWindowError, NavEvent,
    StorageClearReport,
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

/// A window whose calls are recorded and whose census is held for ever or answers as scripted: `(total, matched)`, every
/// cookie of the jar and the gog.com ones among them, or the seam's rejection (`None`).
struct Window {
    hold_census: Option<Arc<Notify>>,
    census: Option<(u64, u64)>,
    clear: Option<u64>,
    calls: Mutex<Vec<String>>,
}

impl Window {
    fn full_jar() -> Arc<Window> {
        Window::scripted(Some((3, 3)), Some(3))
    }

    fn scripted(census: Option<(u64, u64)>, clear: Option<u64>) -> Arc<Window> {
        Arc::new(Window {
            hold_census: None,
            census,
            clear,
            calls: Mutex::new(Vec::new()),
        })
    }

    fn held(reached: Arc<Notify>) -> Arc<Window> {
        Arc::new(Window {
            hold_census: Some(reached),
            census: Some((3, 3)),
            clear: Some(3),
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
        domain: String,
        _names: Vec<String>,
    ) -> LoginFuture<CookieRead> {
        assert_eq!(label, COOKIE_CLEAR_NO_WINDOW_LABEL);
        self.note("cookiesForDomain");
        match &self.hold_census {
            Some(reached) => {
                reached.notify_one();
                Box::pin(std::future::pending())
            }
            None => {
                let census = self.census;
                Box::pin(async move {
                    census
                        .map(|(total, matched)| CookieRead {
                            total,
                            matched: (0..matched)
                                .map(|i| LoginCookie {
                                    name: format!("c{i}"),
                                    domain: Some(domain.clone()),
                                    value: String::new(),
                                })
                                .collect(),
                        })
                        .ok_or(LoginWindowError("failed"))
                })
            }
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
        let clear = self.clear;
        Box::pin(async move { clear.ok_or(LoginWindowError("failed")) })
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

/// Delta `gog-logout-cookie-failure-answers-error` (T-92-85): a wipe that failed, or removed nothing from a jar that held
/// gog.com cookies, is answered after the credential side ran; a failed census alone, a clean jar, and a jar of other sites'
/// cookies only (G-92.2-6) are not failures.
#[tokio::test]
async fn a_cookie_wipe_that_did_not_hold_is_answered_after_the_cleanup() {
    for (census, clear, want) in [
        (Some((3, 3)), None, Err("gog_logout:cookies-remain")),
        (Some((3, 3)), Some(0), Err("gog_logout:cookies-remain")),
        (None, Some(3), Ok(())),
        (Some((0, 0)), Some(0), Ok(())),
        (Some((62, 0)), Some(0), Ok(())),
        (Some((3, 3)), Some(3), Ok(())),
    ] {
        let window = Window::scripted(census, clear);
        let env = env(true, Some(window.clone()));
        sign_in(&env);

        let answer = dispatch("gog_logout", &[], &env.ctx).await;

        let want = want.map(|()| Value::Null).map_err(str::to_string);
        assert_eq!(answer, want, "census {census:?}, clear {clear:?}");
        assert_signed_out(&env);
        assert_eq!(signed_out_frames(&env), 1);
    }
}

/// No login window on macOS leaves the embed's cookies unreachable: answered, with the credential side done.
#[tokio::test]
async fn no_login_window_on_macos_answers_cookies_remain_after_the_cleanup() {
    let env = env(true, None);
    sign_in(&env);

    assert_eq!(
        dispatch("gog_logout", &[], &env.ctx).await,
        Err("gog_logout:cookies-remain".to_string())
    );
    assert_signed_out(&env);
}

/// Off macOS there is no cookie step and no window call, whatever the window would do.
#[tokio::test]
async fn off_macos_there_is_no_cookie_step() {
    let window = Window::scripted(None, None);
    let mut env = env(true, Some(window.clone()));
    env.ctx.platform = Platform::Linux;
    sign_in(&env);

    assert_eq!(dispatch("gog_logout", &[], &env.ctx).await, Ok(Value::Null));
    assert_signed_out(&env);
    assert!(window.calls().is_empty());
}

/// Delta `gog-logout-cleanup-runs-every-step` (T-92-84): an `auth.json` that cannot be removed (here a non-empty directory)
/// does not skip the credential cache, the frame, the config clear or the cookie step; it is answered after them.
#[tokio::test]
async fn an_auth_json_that_cannot_be_removed_is_answered_after_every_other_step_ran() {
    let window = Window::full_jar();
    let env = env(true, Some(window.clone()));
    sign_in(&env);
    let auth_json = &env.ctx.paths.auth_json;
    std::fs::remove_file(auth_json).unwrap();
    std::fs::create_dir_all(auth_json).unwrap();
    std::fs::write(auth_json.join("kept"), b"x").unwrap();

    let answer = dispatch("gog_logout", &[], &env.ctx).await;

    assert_eq!(answer, Err("gog_logout:credentials-remain".to_string()));
    assert!(auth_json.exists(), "the account file is known to remain");
    assert!(!credentials::is_fresh(&env.ctx));
    assert!(store(&env.ctx, GogStore::Config)
        .unwrap()
        .snapshot()
        .is_empty());
    assert!(cache(&env.ctx, GogCache::ApiInfo)
        .unwrap()
        .entries()
        .is_empty());
    assert_eq!(signed_out_frames(&env), 1);
    assert_eq!(window.calls(), ["cookiesForDomain", "clearCookies"]);
}

/// A config store that cannot be emptied (a file that is not JSON, which the host opens read-only and never overwrites)
/// does not skip `auth.json`, the credential cache, the frame or the cookie step; it is answered `store-unavailable`.
#[tokio::test]
async fn a_config_store_that_cannot_be_emptied_is_answered_after_every_other_step_ran() {
    let window = Window::full_jar();
    let env = env(true, Some(window.clone()));
    let ctx = &env.ctx;
    std::fs::create_dir_all(&ctx.paths.store_dir).unwrap();
    std::fs::write(ctx.paths.store_dir.join("config.json"), b"not json").unwrap();
    std::fs::write(&ctx.paths.auth_json, br#"{"placeholder":true}"#).unwrap();
    cache(ctx, GogCache::ApiInfo)
        .unwrap()
        .set("seeded", Json::from(json!({})))
        .unwrap();
    let fresh = parsed::credentials(r#"{"access_token": "t", "expires_in": 3600, "user_id": "1"}"#)
        .unwrap();
    credentials::seed_from_login(ctx, &fresh);

    let answer = dispatch("gog_logout", &[], ctx).await;

    assert_eq!(answer, Err("gog_logout:store-unavailable".to_string()));
    assert!(!ctx.paths.auth_json.exists());
    assert!(!credentials::is_fresh(ctx));
    assert!(cache(ctx, GogCache::ApiInfo).unwrap().entries().is_empty());
    assert_eq!(signed_out_frames(&env), 1);
    assert_eq!(window.calls(), ["cookiesForDomain", "clearCookies"]);
    assert_eq!(
        std::fs::read(ctx.paths.store_dir.join("config.json")).unwrap(),
        b"not json",
        "the unreadable file was not overwritten"
    );
}

/// A cache file that is not JSON cannot be emptied: the other caches, the config store, `auth.json` and the credential cache
/// still are, and the answer is `store-unavailable`.
#[tokio::test]
async fn a_cache_that_cannot_be_emptied_does_not_skip_the_rest() {
    let window = Window::full_jar();
    let env = env(true, Some(window.clone()));
    sign_in(&env);
    let ctx = &env.ctx;
    cache(ctx, GogCache::InstallInfo)
        .unwrap()
        .set("seeded", Json::from(json!({})))
        .unwrap();
    // The host's own handle on the cache file still works; only a cache that is unreadable when opened cannot be cleared.
    let broken = ctx.launch.engine.paths.user_data.join("store_cache");
    std::fs::write(broken.join("gog_achievements.json"), b"not json").unwrap();

    let answer = dispatch("gog_logout", &[], ctx).await;

    assert_eq!(answer, Err("gog_logout:store-unavailable".to_string()));
    assert_signed_out(&env);
    assert!(cache(ctx, GogCache::InstallInfo)
        .unwrap()
        .entries()
        .is_empty());
    assert_eq!(window.calls(), ["cookiesForDomain", "clearCookies"]);
}
