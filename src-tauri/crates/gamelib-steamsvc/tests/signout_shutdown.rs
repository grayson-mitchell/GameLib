//! A shutdown that cuts a sign-out short must not leave the user signed in (90 WR-05, quick 261223-h05): the
//! config keys are deleted and the Keychain delete is issued before the network logoff is awaited. The shutdown
//! token is the process-wide one and cannot be un-cancelled, so this is its own test binary (a process of its
//! own), and it is ONE test whose two parts run in order: the second needs the token the first one cancelled.

mod common;
mod signin_harness;

use std::time::Duration;

use common::*;
use gamelib_steamsvc::ports::{ConfigPort, SignInChange};
use serde_json::{json, Value};
use signin_harness::*;

/// A signed-in profile, with the flag a sign-out must also remove, over one inline step: the CM logoff (held by
/// the test and never released) and the Keychain delete.
fn harness() -> Harness {
    let case = Case {
        id: "signout--shutdown-inline".to_string(),
        value: json!({
            "family": "signout",
            "case": "signout--shutdown-inline",
            "seed": {
                "config": {
                    "isLoggedIn": true,
                    "credentialsMissing": true,
                    "__internal__": { "gamelib": { "schemaVersion": 1 } },
                    "userData": { "username": "synthetic-user", "steamId": "76561190000000001" }
                },
                "metadata": null,
                "files": {}
            },
            "steps": [{
                "op": "inline",
                "rust": [{ "channel": "steamcm_session_logout", "args": [], "reply": { "ok": true } }],
                "keyring": [{ "op": "delete", "slot": TOKEN_SLOT, "atMs": 0, "reply": null }],
            }],
        }),
    };
    Harness::new(&case, &["steamcm_anon_close"])
}

fn assert_keys_gone(h: &Harness, at: &str) {
    for key in ["isLoggedIn", "userData", "credentialsMissing"] {
        let value: Option<Value> = h.config.get(key).map(|value| value.to_value());
        assert_eq!(value, None, "{at}: {key} survived the sign-out");
    }
}

#[tokio::test(start_paused = true)]
async fn a_shutdown_that_cuts_a_sign_out_leaves_nobody_signed_in() {
    let shutdown = gamelib_core::shutdown::global();

    // 1. Cut while the CM logoff is in flight.
    let h = harness();
    let _held = h.cm.hold("steamcm_session_logout");
    let signin = h.signin.clone();
    let task = tokio::spawn(async move { signin.sign_out_until_shutdown().await });
    settle().await;
    // A zero budget: it cancels the token and answers what is still registered.
    let _ = shutdown.drain(Duration::ZERO);
    assert!(
        !task.await.expect("the sign-out task ends"),
        "cut mid-logoff: the logoff was held, so it was not run to its end"
    );
    assert_keys_gone(&h, "cut mid-logoff");
    assert!(
        h.order.take().iter().any(|e| e == "keyring_delete"),
        "cut mid-logoff: no Keychain delete was made"
    );
    assert_eq!(h.sink.all(), vec![SignInChange::SignedOut]);
    let mut problems = Vec::new();
    h.finish("cut mid-logoff", &mut problems);
    assert!(problems.is_empty(), "{}", problems.join("\n"));
    let still = shutdown.drain(Duration::ZERO);
    assert!(still.is_empty(), "a registrant was left behind: {still:?}");

    // 2. The token was cancelled before the sign-out's first poll. The config keys are still deleted. In
    // production the Keychain delete is refused here (`offload` answers nothing once shutdown has begun), which
    // the scripted token source does not model, so nothing is asserted about the keyring.
    let h = harness();
    let _held = h.cm.hold("steamcm_session_logout");
    assert!(!h.signin.sign_out_until_shutdown().await);
    assert_keys_gone(&h, "already cancelled");
}
