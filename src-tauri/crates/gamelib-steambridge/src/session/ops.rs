//! The bridged launch session's wire ops (Phase 96.2-11, STM-04): `steambridge_session_phase`, the phase query the TS
//! sync readers of the monitor phase await once the bridge monitor is Rust's (Pitfall 8).
//!
//! They run behind [`crate::ops::dispatch`], which answers `steambridge:not-ready` before the shell installed the bridge
//! context and `steambridge:shutting-down` once shutdown began, and holds the `steambridge` registrant for the op's
//! duration, so nothing here registers again. The ops read the session context ([`super::current`]) and answer
//! `steambridge:not-ready` before the shell's boot installed it; the strict decode and the appId rule run first, so a
//! malformed payload is `bad-args` whether or not a context exists.
//!
//! The decode is strict: one object, every member known (`deny_unknown_fields`), and the appId one to ten ASCII digits
//! (so a text that is not a Steam appId never reaches a registry key or a bottle name). Nothing here logs an argument or an
//! answer and no args type derives `Debug` (T-28-04, T-96.2-27).

use serde::Deserialize;
use serde_json::{json, Value};

use crate::ops::{decode, NOT_READY, SHUTTING_DOWN};

/// The op: the phase of one app's live bridged session.
pub const SESSION_PHASE_OP: &str = "steambridge_session_phase";

/// The most digits of a Steam appId.
const APP_ID_DIGITS_MAX: usize = 10;

fn bad_args(op: &str) -> String {
    format!("{op}:bad-args")
}

/// `true` for one to ten ASCII digits.
fn is_steam_app_id(app_id: &str) -> bool {
    (1..=APP_ID_DIGITS_MAX).contains(&app_id.len()) && app_id.bytes().all(|b| b.is_ascii_digit())
}

/// The one argument object of the ops that name one app and nothing else.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct AppIdArgs {
    app_id: String,
}

/// The op's one argument object, strictly decoded, with an appId that is one to ten digits.
fn decode_app_id(op: &str, args: &[Value]) -> Result<String, String> {
    let a: AppIdArgs = decode(op, args)?;
    if !is_steam_app_id(&a.app_id) {
        return Err(bad_args(op));
    }
    Ok(a.app_id)
}

/// `steambridge_session_phase`: answers `{ phase }`, `'starting'` or `'running'` for an app with a live monitor-phase
/// session and `null` for one with none (the TypeScript `getBottleProcessMonitorPhase` read: a session whose launch has
/// not reached its monitor reads `null`). A payload that is not one strict `{ appId }` object with a digits-only appId of at
/// most ten answers `steambridge_session_phase:bad-args`; before the session context is installed
/// `steambridge:not-ready`; once shutdown began `steambridge:shutting-down`.
pub fn session_phase_op(args: &[Value]) -> Result<Value, String> {
    let app_id = decode_app_id(SESSION_PHASE_OP, args)?;
    let ctx = super::current().ok_or_else(|| NOT_READY.to_string())?;
    if ctx.shutdown.token().is_cancelled() {
        return Err(SHUTTING_DOWN.to_string());
    }
    Ok(json!({ "phase": ctx.registry.monitor_phase(&app_id) }))
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;
    use std::sync::Arc;

    use gamelib_core::shutdown::Shutdown;

    use super::*;
    use crate::bottle::BottleFacts;
    use crate::ops::dispatch;
    use crate::ports::{BridgeCtx, BridgePaths, BridgeStore};
    use crate::session::registry::Phase;
    use crate::session::{install_for_test, reset_for_test, slot_turn, SessionCtx};

    /// A store with no record for any app: the session ops read none.
    struct NoStore;

    impl BridgeStore for NoStore {
        fn bridge_record(&self, _app_id: &str) -> Option<Value> {
            None
        }
        fn replace_bridge_record(&self, _a: &str, _r: Option<Value>) -> Result<bool, String> {
            Err("read-only".to_string())
        }
    }

    fn bridge_ctx(shutdown: Shutdown) -> BridgeCtx {
        BridgeCtx {
            store: Arc::new(NoStore),
            paths: BridgePaths {
                user_home: PathBuf::from("/gamelib-steambridge-test-home"),
                built_shim86: PathBuf::from("steam_api.dll"),
                built_shim64: PathBuf::from("steam_api64.dll"),
            },
            scans: Arc::new(crate::prod::InProcessScans),
            cm: Arc::new(crate::ports::test_support::NoCm),
            shutdown,
        }
    }

    fn phase_args(app_id: &str) -> Vec<Value> {
        vec![json!({ "appId": app_id })]
    }

    /// Installs a fresh session context over `shutdown`.
    fn installed(shutdown: Shutdown) -> Arc<SessionCtx> {
        let ctx = Arc::new(SessionCtx::new(shutdown));
        install_for_test(ctx.clone());
        ctx
    }

    #[test]
    fn a_session_in_starting_answers_starting_and_running_answers_running() {
        let _turn = slot_turn();
        let ctx = installed(Shutdown::new());
        let g = ctx
            .registry
            .begin(
                &ctx.shutdown,
                "206060",
                "GameLibSteamBridge-206060",
                BottleFacts::default(),
            )
            .generation;
        // The launch has begun and no monitor phase exists yet: the TypeScript read answered nothing.
        assert_eq!(
            session_phase_op(&phase_args("206060")),
            Ok(json!({ "phase": null }))
        );
        assert!(ctx.registry.set_phase("206060", g, Phase::Starting));
        assert_eq!(
            session_phase_op(&phase_args("206060")),
            Ok(json!({ "phase": "starting" }))
        );
        assert!(ctx.registry.set_phase("206060", g, Phase::Running));
        assert_eq!(
            session_phase_op(&phase_args("206060")),
            Ok(json!({ "phase": "running" }))
        );
        // Another app's session is not this one's phase.
        assert_eq!(
            session_phase_op(&phase_args("2060600")),
            Ok(json!({ "phase": null }))
        );
        reset_for_test();
    }

    #[test]
    fn an_app_with_no_session_answers_a_null_phase() {
        let _turn = slot_turn();
        installed(Shutdown::new());
        assert_eq!(
            session_phase_op(&phase_args("206060")),
            Ok(json!({ "phase": null }))
        );
        reset_for_test();
    }

    #[test]
    fn a_malformed_payload_answers_bad_args_with_or_without_a_context() {
        let _turn = slot_turn();
        let bad = Err("steambridge_session_phase:bad-args".to_string());
        let payloads: Vec<Vec<Value>> = vec![
            vec![],
            vec![Value::Null],
            vec![json!("206060")],
            vec![json!({})],
            vec![json!({ "appId": 206060 })],
            vec![json!({ "appId": "206060", "extra": 1 })],
            vec![json!({ "appId": "" })],
            vec![json!({ "appId": "2060x" })],
            vec![json!({ "appId": "12345678901" })],
            vec![json!({ "appId": "206060" }), json!({})],
        ];
        for context in [false, true] {
            reset_for_test();
            if context {
                installed(Shutdown::new());
            }
            for payload in &payloads {
                assert_eq!(session_phase_op(payload), bad, "{payload:?}");
            }
        }
        reset_for_test();
    }

    #[test]
    fn before_the_session_context_the_op_answers_not_ready() {
        let _turn = slot_turn();
        reset_for_test();
        assert_eq!(
            session_phase_op(&phase_args("206060")),
            Err(NOT_READY.to_string())
        );
        // Through the dispatcher: the bridge context is there, the session context is not.
        let bridge = bridge_ctx(Shutdown::new());
        assert_eq!(
            dispatch(SESSION_PHASE_OP, Some(&bridge), &phase_args("206060")),
            Err(NOT_READY.to_string())
        );
        // And with no bridge context at all.
        assert_eq!(
            dispatch(SESSION_PHASE_OP, None, &phase_args("206060")),
            Err(NOT_READY.to_string())
        );
    }

    #[test]
    fn once_shutdown_began_the_op_answers_shutting_down() {
        let _turn = slot_turn();
        let shutdown = Shutdown::new();
        installed(shutdown.clone());
        shutdown.token().cancel();
        assert_eq!(
            session_phase_op(&phase_args("206060")),
            Err(SHUTTING_DOWN.to_string())
        );
        // The dispatcher refuses first, over its own context's shutdown.
        let bridge = bridge_ctx(shutdown);
        assert_eq!(
            dispatch(SESSION_PHASE_OP, Some(&bridge), &phase_args("206060")),
            Err(SHUTTING_DOWN.to_string())
        );
        reset_for_test();
    }

    #[test]
    fn the_dispatcher_routes_the_op_and_holds_the_steambridge_registrant() {
        let _turn = slot_turn();
        let shutdown = Shutdown::new();
        let ctx = installed(shutdown.clone());
        ctx.registry.begin(
            &ctx.shutdown,
            "206060",
            "GameLibSteamBridge-206060",
            BottleFacts::default(),
        );
        let bridge = bridge_ctx(shutdown);
        let out = dispatch(SESSION_PHASE_OP, Some(&bridge), &phase_args("206060"));
        assert_eq!(out, Ok(json!({ "phase": null })));
        // The registrant of the op is released on return; only the live session's own is left.
        assert_eq!(
            bridge.shutdown.drain(std::time::Duration::ZERO),
            vec!["steambridge-session"]
        );
        reset_for_test();
    }
}
