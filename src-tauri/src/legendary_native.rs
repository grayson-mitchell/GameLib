//! The native channels of the `legendary` slice (Phase 91.1, 91.1-20, D-22): Epic's sign-in state reads the renderer asks
//! on every Accounts screen and at boot, answered by the shell from Rust over the installed `LegendaryCtx`. The sidecar
//! registers none of them (one owner, D-12).
//!
//! The slice is invoke-only for now, so it has no FIFO worker (a send in a later plan adds one). Each handler validates its
//! arguments first, so a bad call is rejected the same way before and after the context is installed, then answers
//! `<op>:not-ready` until [`legendary_dispatch::install`] has run. The renderer's arguments never reach a log line or an
//! error (T-91.1-44): a rejected call is the fixed invalid-args marker.

use std::sync::Arc;

use gamelib_legendary::ctx::LegendaryCtx;
use serde_json::Value;

use crate::legendary_dispatch::legendary_ctx;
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::legendary_dispatch::tests::bare_ctx;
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
}
