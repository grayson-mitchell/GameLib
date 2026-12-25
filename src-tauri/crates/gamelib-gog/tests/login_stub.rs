//! `gog_login` end to end over the real `gamelib-gog-stub` (92-17, D-20, D-22): the code goes to `gogdl auth --code` in
//! argv only, a completed exchange seeds the stores and the credential cache, sends one `gogSignInChanged` frame and
//! answers the account, and no code or token reaches a log, an answer, a frame or an error.
//!
//! The stub is the user's alternative binary, so the crate resolves it as it resolves the real gogdl; each case it replays
//! is a committed real transcript (`auth-refresh`) or a scripted one the test writes (D-05). `users.gog.com` is a test
//! `Http` that answers one account and records what it was asked.
#![cfg(feature = "harness")]

#[allow(dead_code)]
mod common;

use std::path::Path;
use std::sync::{Arc, Mutex};

use common::*;
use gamelib_core::clock::SystemClock;
use gamelib_core::shutdown::Shutdown;
use gamelib_engine::ctx::{EngineCtx, EnginePaths, Platform as EnginePlatform};
use gamelib_engine::testing::{RecordingUi, UiEvent};
use gamelib_gog::auth::credentials;
use gamelib_gog::auth::user;
use gamelib_gog::ctx::{GogCtx, GogPaths, Platform};
use gamelib_gog::dispatch;
use gamelib_gog::http::{Http, HttpFuture, Request, Response};
use gamelib_gog::stores::{store, GogStore};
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

/// `users.gog.com`, answering one account and keeping what it was asked: the URL and the authorization header.
#[derive(Default)]
struct UsersHttp {
    seen: Mutex<Vec<(String, String)>>,
}

impl Http for UsersHttp {
    fn send(&self, request: Request) -> HttpFuture<'_> {
        let authorization = request
            .headers
            .iter()
            .find(|(name, _)| name.eq_ignore_ascii_case("authorization"))
            .map(|(_, value)| value.clone())
            .unwrap_or_default();
        self.seen
            .lock()
            .unwrap()
            .push((request.url.clone(), authorization));
        Box::pin(async {
            Ok(Response {
                status: 200,
                headers: Vec::new(),
                body: br#"{"username":"Player"}"#.to_vec(),
            })
        })
    }
}

/// A rig whose engine has a recording UI, whose log is recorded and whose `users.gog.com` is [`UsersHttp`].
struct Env {
    rig: Rig,
    ui: Arc<RecordingUi>,
    log: Arc<RecordingLog>,
    http: Arc<UsersHttp>,
}

fn launch_with_ui(
    root: &Path,
    ui: Option<Arc<RecordingUi>>,
    log: Arc<RecordingLog>,
) -> Arc<LaunchCtx> {
    let shutdown = Shutdown::new();
    let mut engine = EngineCtx::new(
        Arc::new(StoreHost::new()),
        Arc::new(SystemClock),
        EnginePlatform::Linux,
        EnginePaths {
            app_folder: root.to_path_buf(),
            user_data: root.to_path_buf(),
            tools_path: root.join("tools"),
            user_home: root.join("home"),
            temp: root.join("temp"),
        },
        shutdown.clone(),
    )
    .with_fetch(Arc::new(StatusPageUp))
    .with_online(true);
    if let Some(ui) = ui {
        engine = engine.with_ui(ui);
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
        InfoPlatform::Linux,
        InfoPaths {
            app_folder: root.to_path_buf(),
            user_data: root.to_path_buf(),
            temp: root.join("temp"),
            public_dir: None,
        },
        "0.11.0".to_string(),
        shutdown,
        Arc::new(ReqwestHttp::new()),
    ));
    let sink: Arc<dyn LaunchLogSink> = log;
    Arc::new(LaunchCtx::new(engine, knownfix, wine, info).with_log_sink(sink))
}

fn env_with(with_ui: bool, alt_bin: bool) -> Env {
    let home = FakeHome::new("gog-login-stub-");
    let root = home.root().to_path_buf();
    if alt_bin {
        std::fs::write(
            root.join("config.json"),
            json!({ "version": "v0", "defaultSettings": { "altGogdlBin": STUB } }).to_string(),
        )
        .unwrap();
    }
    let ui = Arc::new(RecordingUi::new());
    let log = Arc::new(RecordingLog::default());
    let http = Arc::new(UsersHttp::default());
    let ctx = GogCtx::new(
        launch_with_ui(&root, with_ui.then(|| ui.clone()), log.clone()),
        GogPaths::derive(&root, &root, &root.join("tools")),
        Platform::Linux,
    )
    .with_http(http.clone());
    Env {
        rig: Rig {
            home,
            tmp: tempfile::tempdir().unwrap(),
            ctx,
        },
        ui,
        log,
        http,
    }
}

fn env() -> Env {
    env_with(true, true)
}

fn frames(ui: &RecordingUi) -> Vec<(String, Vec<Value>)> {
    ui.events()
        .into_iter()
        .filter_map(|event| match event {
            UiEvent::ShellFrame { channel, args } => Some((channel, args)),
            _ => None,
        })
        .collect()
}

fn set_config(env: &Env, key: &str, value: Json) {
    store(&env.rig.ctx, GogStore::Config)
        .unwrap()
        .set(key, value)
        .unwrap();
}

fn exchange(token: &str) -> String {
    format!(
        "{{\"access_token\": \"{token}\", \"expires_in\": 3600, \"refresh_token\": \"refresh-{token}\", \"user_id\": \"42\"}}\n"
    )
}

/// A scripted case whose stub also writes `auth_file` (as JSON text) to the `--auth-config-path` file, with a plain write that makes no
/// folder, as the real gogdl does before it prints (the stub's `authFile` key).
fn auth_writing_case(dir: &Path, name: &str, stdout: &str, auth_file: Value) -> std::path::PathBuf {
    let case = scripted_case(dir, name, stdout, "", 0);
    std::fs::write(
        case.join("meta.json"),
        json!({ "exit": { "code": 0, "signal": null }, "authFile": auth_file }).to_string(),
    )
    .unwrap();
    case
}

/// The tracer (D-20): the stub's real `auth-refresh` case answers the code exchange. gogdl is run as `auth --code <code>`,
/// the stores and the credential cache are seeded (so the next `gog_credentials` spawns nothing), one `signedIn` frame is
/// sent, the account is answered and the sign-in epoch moves by one.
#[tokio::test]
async fn gog_login_over_the_stub_seeds_the_stores_sends_one_frame_and_answers_the_account() {
    let env = env();
    let rig = &env.rig;
    set_config(&env, "expired", Json::Bool(true));
    let case = transcript("auth-refresh");
    let epoch = credentials::epoch(&rig.ctx);

    let answer = dispatch("gog_login", &[json!("code-1"), rig.host(&case)], &rig.ctx).await;

    // The transcript's own user id and username come back as the account.
    assert_eq!(
        answer,
        Ok(json!({
            "status": "done",
            "data": { "userId": "<USER_ID>", "username": "Player", "galaxyUserId": "<USER_ID>" }
        }))
    );
    assert_eq!(rig.spawn_count(), 1, "one `gogdl auth --code` run");
    let argv = rig.recorded()["argv"].clone();
    assert_eq!(argv[0], "--auth-config-path");
    assert_eq!(
        &argv.as_array().unwrap()[2..],
        &[json!("auth"), json!("--code"), json!("code-1")]
    );

    assert!(user::is_logged_in(&rig.ctx));
    let config = store(&rig.ctx, GogStore::Config).unwrap();
    assert_eq!(config.get("expired"), None, "the expiry flag is gone");
    assert!(config.get("userData").is_some());
    assert_eq!(credentials::epoch(&rig.ctx), epoch + 1);
    assert!(credentials::is_fresh(&rig.ctx));
    assert_eq!(
        frames(&env.ui),
        vec![(
            "gogSignInChanged".to_string(),
            vec![json!({ "kind": "signedIn" })]
        )]
    );
    // The account was read with the token the exchange had just made: one request, no second `gogdl auth`.
    assert_eq!(env.http.seen.lock().unwrap().len(), 1);

    let credentials = dispatch("gog_credentials", &[rig.host(&case)], &rig.ctx).await;
    assert_eq!(
        credentials,
        Ok(json!({ "credentialsPresent": true, "verdict": "healthy" }))
    );
    assert_eq!(rig.spawn_count(), 1, "the seeded cache answered");
}

/// An empty, non-string or `null` code is a refusal before any runner call: one Backend warning, no frame, no store.
#[tokio::test]
async fn an_empty_or_non_string_code_answers_error_with_no_runner_call() {
    for code in [json!(""), json!(7), Value::Null, json!(["x"]), json!({})] {
        let env = env();
        let rig = &env.rig;
        let case = transcript("auth-refresh");

        let answer = dispatch("gog_login", &[code.clone(), rig.host(&case)], &rig.ctx).await;

        assert_eq!(answer, Ok(json!({ "status": "error" })), "{code}");
        assert_eq!(rig.spawn_count(), 0, "{code}");
        let lines = env.log.all();
        assert_eq!(
            lines,
            vec![
                "WARNING [Backend] [runnerAuthFlowRegistration] authGOG rejected: code must be a non-empty string"
                    .to_string()
            ],
            "{code}"
        );
        assert!(frames(&env.ui).is_empty());
        assert!(!user::is_logged_in(&rig.ctx));
        assert!(
            !rig.ctx.paths.store_dir.exists(),
            "a refused code creates nothing on disk: {code}"
        );
    }
}

/// The first sign-in on a new profile: no `gog_store` exists, and gogdl writes `auth.json` with a plain open that makes no
/// folder. The sign-in completes only because GameLib made the folder first, and it made it private (the token file's
/// protection is the folder's mode). Nothing opens a store for writing before the login, which would hide the fault.
#[tokio::test]
async fn a_first_sign_in_without_a_gog_store_folder_creates_it_privately_and_completes() {
    let env = env();
    let rig = &env.rig;
    let case = auth_writing_case(
        rig.tmp.path(),
        "first-sign-in",
        &exchange("tok-first-1"),
        json!({ "tokens": "written by gogdl" }),
    );
    assert!(!rig.ctx.paths.store_dir.exists(), "a new profile");

    let answer = dispatch(
        "gog_login",
        &[json!("code-first"), rig.host(&case)],
        &rig.ctx,
    )
    .await
    .unwrap();

    assert_eq!(answer["status"], "done", "{answer}");
    assert_eq!(rig.spawn_count(), 1, "one `gogdl auth --code` run");
    let written = std::fs::read_to_string(&rig.ctx.paths.auth_json).unwrap();
    assert_eq!(
        serde_json::from_str::<Value>(&written).unwrap(),
        json!({ "tokens": "written by gogdl" }),
        "gogdl's file is where the runner pointed it"
    );
    assert!(user::is_logged_in(&rig.ctx));
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = std::fs::metadata(&rig.ctx.paths.store_dir)
            .unwrap()
            .permissions()
            .mode()
            & 0o777;
        assert_eq!(mode, 0o700, "the folder holding the tokens is private");
    }
}

/// A sign-in folder that cannot be made (the user-data folder is a regular file) is the one fixed log line and `error`:
/// gogdl is never started, and neither the code nor the profile's path reaches the log or the answer.
#[tokio::test]
async fn a_sign_in_folder_that_cannot_be_made_answers_error_without_running_gogdl() {
    const CODE: &str = "code-PLANTED-18";
    let mut env = env();
    let root = env.rig.home.root().to_path_buf();
    let blocker = root.join("not-a-folder");
    std::fs::write(&blocker, "a file, not a folder").unwrap();
    env.rig.ctx.paths = GogPaths::derive(&root, &blocker, &root.join("tools"));
    let rig = &env.rig;
    let case = auth_writing_case(
        rig.tmp.path(),
        "blocked",
        &exchange("tok-blocked"),
        json!({}),
    );

    let answer = dispatch("gog_login", &[json!(CODE), rig.host(&case)], &rig.ctx).await;

    assert_eq!(answer, Ok(json!({ "status": "error" })));
    assert_eq!(rig.spawn_count(), 0, "gogdl was not started");
    assert!(frames(&env.ui).is_empty());
    assert!(!user::is_logged_in(&rig.ctx));
    let lines = env.log.all();
    assert_eq!(
        lines,
        vec![
            "INFO [Gog] Logging using GOG credentials".to_string(),
            "ERROR [Gog] GOG login: the sign-in folder could not be created".to_string(),
        ]
    );
    let root_text = root.to_string_lossy().into_owned();
    for line in &lines {
        assert!(!line.contains(CODE) && !line.contains(&root_text), "{line}");
    }
}

/// A `{"error": true}` answer is gogdl refusing the code: `error`, no store change, no frame, the epoch does not move.
#[tokio::test]
async fn a_gogdl_error_answers_error_and_changes_nothing() {
    let env = env();
    let rig = &env.rig;
    let case = scripted_case(rig.tmp.path(), "refused", "{\"error\": true}\n", "", 0);
    let epoch = credentials::epoch(&rig.ctx);

    let answer = dispatch("gog_login", &[json!("code-2"), rig.host(&case)], &rig.ctx).await;

    assert_eq!(answer, Ok(json!({ "status": "error" })));
    assert_eq!(rig.spawn_count(), 1);
    assert!(!user::is_logged_in(&rig.ctx));
    assert!(!credentials::is_fresh(&rig.ctx));
    assert_eq!(credentials::epoch(&rig.ctx), epoch);
    assert!(frames(&env.ui).is_empty());
    assert!(env.http.seen.lock().unwrap().is_empty());
}

/// T-92-83: stdout that is not JSON logs its length and nothing else; the planted code and token are in no log line, no
/// answer and no frame.
#[tokio::test]
async fn a_parse_failure_logs_the_stdout_length_and_never_the_text() {
    const CODE: &str = "code-PLANTED-17";
    const TOKEN: &str = "tok-PLANTED-17";
    let env = env();
    let rig = &env.rig;
    let stdout = format!("access_token={TOKEN}\n");
    let case = scripted_case(
        rig.tmp.path(),
        "unparseable",
        &stdout,
        &format!("stderr {TOKEN}\n"),
        0,
    );

    let answer = dispatch("gog_login", &[json!(CODE), rig.host(&case)], &rig.ctx).await;

    assert_eq!(answer, Ok(json!({ "status": "error" })));
    let want = format!(
        "ERROR [Gog] GOG login failed to parse std output from gogdl. stdoutLength: {}",
        stdout.trim().len()
    );
    let lines = env.log.all();
    assert!(lines.contains(&want), "{lines:?}");
    for line in &lines {
        assert!(!line.contains(TOKEN) && !line.contains(CODE), "{line}");
    }
    assert!(!answer.unwrap().to_string().contains(TOKEN));
    assert!(frames(&env.ui).is_empty());
    assert!(!user::is_logged_in(&rig.ctx));
}

/// T-92-82: on a success the code is in argv and nowhere else, and the token the exchange printed is in no log line, no
/// answer, no frame and no error.
#[tokio::test]
async fn a_planted_code_and_token_are_in_no_log_answer_frame_or_error() {
    const CODE: &str = "code-PLANTED-17";
    const TOKEN: &str = "tok-PLANTED-17";
    let env = env();
    let rig = &env.rig;
    let case = scripted_case(rig.tmp.path(), "planted", &exchange(TOKEN), "", 0);

    let answer = dispatch("gog_login", &[json!(CODE), rig.host(&case)], &rig.ctx)
        .await
        .unwrap();

    assert_eq!(answer["status"], "done");
    assert!(
        rig.recorded()["argv"]
            .as_array()
            .unwrap()
            .contains(&json!(CODE)),
        "the code reached gogdl in argv"
    );
    let mut seen = env.log.all();
    seen.push(answer.to_string());
    seen.extend(frames(&env.ui).iter().map(|f| format!("{f:?}")));
    for text in &seen {
        assert!(!text.contains(TOKEN) && !text.contains(CODE), "{text}");
    }
    // The token did reach `users.gog.com`, as a bearer header, and nowhere else.
    let sent = env.http.seen.lock().unwrap().clone();
    assert_eq!(sent.len(), 1);
    assert!(sent[0].1.contains(TOKEN));
}

/// An exchange gogdl accepted without a token (`null`, `{}`) is refused before any store changes: nobody is signed in.
#[tokio::test]
async fn an_accepted_exchange_without_a_token_is_refused_before_any_store_changes() {
    for stdout in ["null\n", "{}\n", "{\"access_token\": \"\"}\n", "[]\n"] {
        let env = env();
        let rig = &env.rig;
        let case = scripted_case(rig.tmp.path(), "no-token", stdout, "", 0);

        let answer = dispatch("gog_login", &[json!("code-3"), rig.host(&case)], &rig.ctx).await;

        assert_eq!(answer, Ok(json!({ "status": "error" })), "{stdout}");
        assert!(!user::is_logged_in(&rig.ctx), "{stdout}");
        assert!(frames(&env.ui).is_empty(), "{stdout}");
        assert!(!credentials::is_fresh(&rig.ctx), "{stdout}");
    }
}

/// With no UI installed (the CLI) a sign-in still completes and nothing is sent; a send never logs.
#[tokio::test]
async fn without_a_ui_nothing_is_sent_and_the_sign_in_still_completes() {
    let env = env_with(false, true);
    let rig = &env.rig;
    let case = transcript("auth-refresh");

    let answer = dispatch("gog_login", &[json!("code-4"), rig.host(&case)], &rig.ctx)
        .await
        .unwrap();

    assert_eq!(answer["status"], "done");
    assert!(user::is_logged_in(&rig.ctx));
    assert!(env.ui.events().is_empty());
    assert!(
        env.log
            .all()
            .iter()
            .all(|line| !line.contains("SignInChanged")),
        "{:?}",
        env.log.all()
    );
}

/// A run that cannot start (no gogdl binary) is a logged `error` answer: nothing signed in, nothing sent.
#[tokio::test]
async fn a_run_that_cannot_start_answers_error_with_one_fixed_line() {
    let env = env_with(true, false);
    let rig = &env.rig;
    let case = transcript("auth-refresh");

    let answer = dispatch("gog_login", &[json!("code-5"), rig.host(&case)], &rig.ctx).await;

    assert_eq!(answer, Ok(json!({ "status": "error" })));
    assert_eq!(rig.spawn_count(), 0);
    assert!(!user::is_logged_in(&rig.ctx));
    assert!(frames(&env.ui).is_empty());
    let lines = env.log.all();
    assert!(
        lines
            .iter()
            .any(|l| l.starts_with("ERROR [Gog] GOG login could not run gogdl")),
        "{lines:?}"
    );
    assert!(lines.iter().all(|l| !l.contains("code-5")), "{lines:?}");
}

/// The op's arguments are `[code, host]` exactly: a missing host is the fixed `bad-args`, which never echoes the code.
#[tokio::test]
async fn the_arguments_are_the_code_then_the_host() {
    let env = env();
    let answer = dispatch("gog_login", &[json!("code-PLANTED-6")], &env.rig.ctx).await;
    assert_eq!(answer, Err("gog_login:bad-args".to_string()));
    assert_eq!(env.rig.spawn_count(), 0);
}
