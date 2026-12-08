//! The native channels of the `legendary` slice (Phase 91.1, 91.1-20, D-22): Epic's sign-in state reads the renderer asks
//! on every Accounts screen and at boot, answered by the shell from Rust over the installed `LegendaryCtx`. The sidecar
//! registers none of them (one owner, D-12).
//!
//! `isLoggedIn` is whether legendary's `user.json` exists, `getUserInfo` the signed-in account (and the stored `userInfo`
//! kept in step with it), `getEpicGamesStatus` whether the Epic status page says the service is down. 91.1-21 adds
//! `getGameOverride` (the overrides document the install dialog reads), `getGameSdl` (a title's selective-download list)
//! and `egsSync` (the Epic Games Launcher sync toggle), each over the crate's own op.
//!
//! The slice is invoke-only for now, so it has no FIFO worker (a send in a later plan adds one). Each handler validates its
//! arguments first, so a bad call is rejected the same way before and after the context is installed, then answers
//! `<op>:not-ready` until [`legendary_dispatch::install`] has run. The renderer's arguments never reach a log line or an
//! error (T-91.1-44): a rejected call is the fixed invalid-args marker.

use std::sync::Arc;

use gamelib_legendary::ctx::LegendaryCtx;
use serde_json::Value;

use crate::legendary_dispatch::{legendary_ctx, os_user_name};
use crate::native_router::{invalid_args, NativeCtx, NativeFuture};

/// Every channel here takes no argument.
fn parse_no_args(channel: &'static str, args: &[Value]) -> Result<(), String> {
    if args.is_empty() {
        Ok(())
    } else {
        Err(invalid_args(channel, &["(args)"], &["too_big"]))
    }
}

/// The body of the native `isLoggedIn` handler over a given context: whether `<config>/user.json` exists
/// (`LegendaryUser.isLoggedIn`). One file existence check, so it runs inline.
async fn is_logged_in_over(
    ctx: Option<Arc<LegendaryCtx>>,
    args: Vec<Value>,
) -> Result<Value, String> {
    parse_no_args("isLoggedIn", &args)?;
    let ctx = ctx.ok_or_else(|| "legendary_is_logged_in:not-ready".to_string())?;
    Ok(Value::Bool(gamelib_legendary::disk::user::is_logged_in(
        &ctx.paths,
    )))
}

/// The native `isLoggedIn` handler (slice `legendary`, D-22): `true` when Epic's `user.json` exists.
pub(crate) fn is_logged_in(_ctx: Arc<NativeCtx>, args: Vec<Value>) -> NativeFuture {
    Box::pin(is_logged_in_over(legendary_ctx().cloned(), args))
}

/// The body of the native `getUserInfo` handler over a given context and OS user source: `LegendaryUser.getUserInfo`, which reads
/// `user.json`, stores the account as `userInfo` and answers `{ account_id, displayName, user }`, or answers nothing for a signed-out
/// account (the stored `userInfo` deleted) and for a `user.json` that does not parse (logged, the stored one kept). Nothing is the JSON
/// `null` the renderer reads as `undefined`, as `humbleGetUserInfo` does. The OS user (a passwd lookup) and the file and store work run
/// on the blocking pool, under the crate's shutdown registrant.
async fn user_info_over(
    ctx: Option<Arc<LegendaryCtx>>,
    os_user: fn() -> String,
    args: Vec<Value>,
) -> Result<Value, String> {
    parse_no_args("getUserInfo", &args)?;
    let ctx = ctx.ok_or_else(|| "legendary_user_info:not-ready".to_string())?;
    let blocking_ctx = Arc::clone(&ctx);
    gamelib_legendary::guarded("legendary_user_info", &ctx, async move {
        tauri::async_runtime::spawn_blocking(move || {
            let user = os_user();
            gamelib_legendary::auth::user_info::get_user_info(&blocking_ctx, &user)
                .map_or(Value::Null, |info| info.to_value())
        })
        .await
        .map_err(|_| "legendary_user_info:failed".to_string())
    })
    .await
}

/// The native `getUserInfo` handler (slice `legendary`, D-22): the signed-in Epic account, or `null` (the TypeScript's `undefined`).
pub(crate) fn get_user_info(_ctx: Arc<NativeCtx>, args: Vec<Value>) -> NativeFuture {
    Box::pin(user_info_over(legendary_ctx().cloned(), os_user_name, args))
}

/// The body of the native `getEpicGamesStatus` handler over a given context: `isEpicServiceOffline` for the Epic Games Store, through the
/// crate's `EpicStatus` seam (the launch crate's one check). `true` when the app is not online (no request is made), when the status
/// page says `major_outage` (D-27: no other level counts) or cannot be reached; the check shows its own notification and logs its own
/// fixed lines. The one request carries the launch crate's timeout, and the wait is on the async runtime, never `block_on`.
async fn epic_status_over(
    ctx: Option<Arc<LegendaryCtx>>,
    args: Vec<Value>,
) -> Result<Value, String> {
    parse_no_args("getEpicGamesStatus", &args)?;
    let ctx = ctx.ok_or_else(|| "legendary_epic_status:not-ready".to_string())?;
    gamelib_legendary::guarded("legendary_epic_status", &ctx, async {
        Ok(Value::Bool(ctx.epic().offline().await))
    })
    .await
}

/// The native `getEpicGamesStatus` handler (slice `legendary`, D-22): whether Epic is offline.
pub(crate) fn get_epic_games_status(_ctx: Arc<NativeCtx>, args: Vec<Value>) -> NativeFuture {
    Box::pin(epic_status_over(legendary_ctx().cloned(), args))
}

/// The native `getGameOverride` handler body over a given context: `LegendaryLibraryManager.getGameOverride`, through the crate's
/// `legendary_game_override` op (the `legendary_games_override` cache, seven days, else `heroic.legendary.gl`). Answers the overrides
/// document, or `null` (the TypeScript's `undefined`) when the answer had no `game_overrides`; a failed fetch is the op's fixed
/// `legendary_game_override:failed`, a rejection as the TS's rethrow was. The fetch waits on the async runtime, never `block_on`, and the
/// op holds the crate's shutdown registrant for its lifetime.
async fn game_override_over(
    ctx: Option<Arc<LegendaryCtx>>,
    args: Vec<Value>,
) -> Result<Value, String> {
    parse_no_args("getGameOverride", &args)?;
    let ctx = ctx.ok_or_else(|| "legendary_game_override:not-ready".to_string())?;
    gamelib_legendary::dispatch("legendary_game_override", &[], &ctx).await
}

/// The native `getGameOverride` handler (slice `legendary`, D-22): the Legendary game-overrides document, or `null`.
pub(crate) fn get_game_override(_ctx: Arc<NativeCtx>, args: Vec<Value>) -> NativeFuture {
    Box::pin(game_override_over(legendary_ctx().cloned(), args))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::legendary_dispatch::build_ctx;
    use crate::legendary_dispatch::tests::{bare_ctx, launch_over};
    use gamelib_legendary::ctx::Platform;
    use gamelib_legendary::testing::ScriptedEpicStatus;
    use gamelib_testutil::FakeHome;
    use serde_json::json;
    use tauri::async_runtime::block_on;

    #[test]
    fn is_logged_in_follows_the_user_json_file() {
        let home = FakeHome::new("legendary-native-logged-in-");
        let ctx = bare_ctx(&home);
        assert_eq!(
            block_on(is_logged_in_over(Some(Arc::clone(&ctx)), vec![])),
            Ok(json!(false))
        );
        std::fs::create_dir_all(&ctx.paths.config_dir).unwrap();
        std::fs::write(&ctx.paths.user_json, "{}").unwrap();
        assert_eq!(
            block_on(is_logged_in_over(Some(ctx), vec![])),
            Ok(json!(true))
        );
    }

    #[test]
    fn is_logged_in_rejects_an_argument_before_and_after_install_and_never_echoes_it() {
        let home = FakeHome::new("legendary-native-logged-in-args-");
        let installed = bare_ctx(&home);
        let secret = "SECRET-native-argument-17";
        for ctx in [None, Some(installed)] {
            for args in [vec![json!(secret)], vec![json!({ "x": secret })]] {
                let err = block_on(is_logged_in_over(ctx.clone(), args)).unwrap_err();
                assert!(err.contains("too_big"), "{err}");
                assert!(!err.contains(secret), "{err}");
            }
        }
    }

    #[test]
    fn is_logged_in_before_install_is_not_ready() {
        assert_eq!(
            block_on(is_logged_in_over(None, vec![])),
            Err("legendary_is_logged_in:not-ready".to_string())
        );
    }

    fn tester() -> String {
        "tester".to_string()
    }

    fn signed_in(ctx: &LegendaryCtx, user_json: &str) {
        std::fs::create_dir_all(&ctx.paths.config_dir).unwrap();
        std::fs::write(&ctx.paths.user_json, user_json).unwrap();
    }

    #[test]
    fn get_user_info_answers_the_signed_in_account_and_nothing_when_signed_out() {
        let home = FakeHome::new("legendary-native-user-info-");
        let ctx = bare_ctx(&home);
        // Signed out: nothing, as the TS answered `undefined`.
        assert_eq!(
            block_on(user_info_over(Some(Arc::clone(&ctx)), tester, vec![])),
            Ok(Value::Null)
        );
        signed_in(
            &ctx,
            r#"{"account_id":"abc123","displayName":"Ada","other":"ignored"}"#,
        );
        assert_eq!(
            block_on(user_info_over(Some(Arc::clone(&ctx)), tester, vec![])),
            Ok(json!({ "account_id": "abc123", "displayName": "Ada", "user": "tester" }))
        );
        // A file that does not parse answers nothing (the crate logs it and keeps the stored account).
        signed_in(&ctx, "{not json");
        assert_eq!(
            block_on(user_info_over(Some(Arc::clone(&ctx)), tester, vec![])),
            Ok(Value::Null)
        );
        // Signing out again: nothing.
        std::fs::remove_file(&ctx.paths.user_json).unwrap();
        assert_eq!(
            block_on(user_info_over(Some(ctx), tester, vec![])),
            Ok(Value::Null)
        );
    }

    #[test]
    fn get_user_info_answers_a_missing_field_as_absent() {
        let home = FakeHome::new("legendary-native-user-info-fields-");
        let ctx = bare_ctx(&home);
        signed_in(&ctx, r#"{"displayName":"Ada"}"#);
        assert_eq!(
            block_on(user_info_over(Some(ctx), tester, vec![])),
            Ok(json!({ "displayName": "Ada", "user": "tester" }))
        );
    }

    #[test]
    fn get_user_info_rejects_an_argument_before_and_after_install_and_is_not_ready_before() {
        let home = FakeHome::new("legendary-native-user-info-args-");
        let installed = bare_ctx(&home);
        let secret = "SECRET-user-info-argument-5";
        for ctx in [None, Some(installed)] {
            for args in [vec![json!(secret)], vec![json!({ "x": secret })]] {
                let err = block_on(user_info_over(ctx.clone(), tester, args)).unwrap_err();
                assert!(err.contains("too_big"), "{err}");
                assert!(!err.contains(secret), "{err}");
            }
        }
        assert_eq!(
            block_on(user_info_over(None, tester, vec![])),
            Err("legendary_user_info:not-ready".to_string())
        );
    }

    fn status_ctx(home: &FakeHome, offline: bool) -> (Arc<LegendaryCtx>, Arc<ScriptedEpicStatus>) {
        let status = ScriptedEpicStatus::new(offline);
        let ctx = build_ctx(launch_over(home.root()), Platform::Linux, None)
            .with_epic_status(status.clone());
        (Arc::new(ctx), status)
    }

    #[test]
    fn get_epic_games_status_answers_what_the_status_check_answers() {
        let home = FakeHome::new("legendary-native-status-");
        for offline in [false, true] {
            let (ctx, status) = status_ctx(&home, offline);
            assert_eq!(
                block_on(epic_status_over(Some(ctx), vec![])),
                Ok(json!(offline))
            );
            assert_eq!(status.asks(), 1, "one status check per call");
        }
    }

    #[test]
    fn get_epic_games_status_rejects_an_argument_without_asking_and_is_not_ready_before_install() {
        let home = FakeHome::new("legendary-native-status-args-");
        let (installed, status) = status_ctx(&home, false);
        let secret = "SECRET-status-argument-9";
        for ctx in [None, Some(installed)] {
            for args in [vec![json!(secret)], vec![json!(null)]] {
                let err = block_on(epic_status_over(ctx.clone(), args)).unwrap_err();
                assert!(err.contains("too_big"), "{err}");
                assert!(!err.contains(secret), "{err}");
            }
        }
        assert_eq!(status.asks(), 0, "a rejected call asks nothing");
        assert_eq!(
            block_on(epic_status_over(None, vec![])),
            Err("legendary_epic_status:not-ready".to_string())
        );
    }

    #[test]
    fn get_game_override_answers_the_cached_document_and_rejects_an_argument() {
        let home = FakeHome::new("legendary-native-override-");
        let ctx = bare_ctx(&home);
        let document = json!({ "sdl_config": { "abc": 1 }, "reorder_optimization": {}, "executable_override": {} });
        gamelib_legendary::stores::set_games_override(
            &ctx,
            gamelib_store::json::parse(document.to_string().as_bytes()).unwrap(),
        )
        .unwrap();
        assert_eq!(
            block_on(game_override_over(Some(Arc::clone(&ctx)), vec![])),
            Ok(document)
        );
        let secret = "SECRET-override-argument-3";
        for installed in [None, Some(ctx)] {
            for args in [vec![json!(secret)], vec![json!(null)]] {
                let err = block_on(game_override_over(installed.clone(), args)).unwrap_err();
                assert!(err.contains("too_big"), "{err}");
                assert!(!err.contains(secret), "{err}");
            }
        }
        assert_eq!(
            block_on(game_override_over(None, vec![])),
            Err("legendary_game_override:not-ready".to_string())
        );
    }
}
