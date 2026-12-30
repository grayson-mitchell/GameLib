//! The bridge uninstall op (95.3-07, STM-03): the Rust twin of `uninstallBridgeGame` (`uninstallBridge.ts`) over
//! `removePerGameBridgeBottle` (`bridgeBottleLifecycle.ts`), the tracer for the maintenance path.
//!
//! The flow, in the TypeScript order:
//!
//! 0. the bottle is scanned (`scan_bridge_bottle`, quick 261231-cdj) and compared with the report the user saw
//!    (`bottle`). A bottle that holds more answers [`CONTENTS_CHANGED`] with nothing called;
//! 1. the removal of the app's own per-game bottle through the engine's guarded op (`engine_bottle_remove_bridge`
//!    over [`BridgeEngine`], D-02). The request is the install's own ([`removal_request`]): the app id and the
//!    caller's guard facts, never a bottle name or a path. The engine derives `GameLibSteamBridge-<appId>`, and its
//!    guard refuses before any spawn, so the shared bottle can never be addressed (T-95.3-13). A non-numeric app id
//!    is not refused here: it reaches the engine's name guard and answers `error`, as the TypeScript did;
//! 2. for `removed` and `absent` (an idempotent second uninstall answers `absent`), the owner's
//!    `uninstall_observe` with source `bridge` and the TypeScript-gathered `roots` and `bridgeAuthoritative`. A
//!    refused or failed removal runs no observe. An observe failure answers [`OBSERVE_FAILED`].
//!
//! The answer is `{ outcome: 'removed' | 'absent' }`, `{ outcome: 'refused', reason, otherKey? }` or
//! `{ outcome: 'error', error }`. The refusal notice, the failure notice and the settling frames stay in the TS
//! driver (OD-F, 95.3-14); the crate never calls TS (D-03).
//!
//! One uninstall runs per app id at a time, on the shared flight table; a second answers `steambridge_uninstall:busy`
//! and runs nothing. Off macOS the op answers [`NOT_MACOS`] and touches nothing.
//!
//! Secret hygiene (T-28-04, T-95.3-15): one log line per outcome, naming the app id (digits only) and a word.
//! Nothing here logs an argument, a path or a record.

use gamelib_steaminstall::bridge_contents::{scan_bridge_bottle, BottleContents};
use gamelib_steamlib::dispatch::MAX_PATH_LEN;
use gamelib_steampoll::acf_state::PollRoots;
use serde::Deserialize;
use serde_json::{json, Value};

use crate::flight::{single_flight, FlightKind};
use crate::install::flow::{log_word, removal_request, REMOVE_BRIDGE_OP};
use crate::install::{self, InstallCtx, RemovalFacts};
use crate::ops::{ID_MAX, NOT_READY, SHUTTING_DOWN};
use crate::ports::BridgeCtx;

use super::MaintenanceCtx;

/// `steambridge_uninstall`'s channel name.
pub const UNINSTALL_OP: &str = "steambridge_uninstall";

/// What the op answers off macOS: it touched nothing.
pub const NOT_MACOS: &str = "steambridge_uninstall:not-macos";

/// What the op answers when the owner's observation failed after a removed or absent bottle.
pub const OBSERVE_FAILED: &str = "steambridge_uninstall:observe-failed";

/// What the op answers when the bottle holds something the user was not shown: it removed nothing.
pub const CONTENTS_CHANGED: &str = "steambridge_uninstall:contents-changed";

/// The reply text the TypeScript mapped an unreadable removal reply to (`UNEXPECTED_REMOVE_REPLY`).
pub const UNEXPECTED_REMOVE_REPLY: &str = "Bottle removal answered unexpectedly";

/// The observation source of a bridge uninstall.
const OBSERVE_SOURCE: &str = "bridge";

fn utf16_len(s: &str) -> usize {
    s.encode_utf16().count()
}

/// The facts the owner's observation needs: the roots the TypeScript gathered (`steamRoot` and the two optional
/// steamapps roots), decoded by [`observe_roots`], and whether the bridge is authoritative.
///
/// The `Debug` derive is deliberately absent (T-28-04): the roots are paths.
#[derive(Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ObserveFacts {
    pub roots: Value,
    pub bridge_authoritative: bool,
}

/// What the uninstall box showed about the bottle (quick 261231-cdj). A caller that showed nothing sends an empty,
/// complete report, which allows only a bottle that scans complete and empty.
///
/// The `Debug` derive is deliberately absent (T-28-04): the report holds the user's names.
#[derive(Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ShownBottle {
    pub contents: BottleContents,
}

/// `steambridge_uninstall`'s one argument object. No bottle is named: the engine derives it from the app id.
///
/// The `Debug` derive is deliberately absent (T-28-04): the facts hold paths.
#[derive(Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct UninstallArgs {
    pub app_id: String,
    /// The removal's guard facts, as the install sends them.
    pub removal: RemovalFacts,
    /// The observation's facts.
    pub observe: ObserveFacts,
    /// What the user saw in the bottle. Only ever compared with this process's own scan (T-cdj-01).
    pub bottle: ShownBottle,
}

impl UninstallArgs {
    /// The app id within [`ID_MAX`] (UTF-16 code units, as zod counts), the removal facts within their bounds and
    /// the observation's roots ones the owner will accept ([`observe_roots`]).
    pub fn within_bounds(&self) -> bool {
        utf16_len(&self.app_id) <= ID_MAX
            && self.removal.within_bounds()
            && observe_roots(&self.observe.roots).is_some()
            && self.bottle.contents.within_bounds()
    }
}

/// The observation's roots as the owner reads them: an object holding the poll roots and no other member, each
/// path within [`MAX_PATH_LEN`]; `None` otherwise. The op asks before it removes anything (95.3 WR-01): a payload
/// the observation would refuse must not cost the user the bottle first.
pub(crate) fn observe_roots(roots: &Value) -> Option<PollRoots> {
    if !roots.is_object() {
        return None;
    }
    let roots: PollRoots = serde_json::from_value(roots.clone()).ok()?;
    let within = |path: &str| path.chars().count() <= MAX_PATH_LEN;
    (within(&roots.steam_root)
        && roots.bottle_steamapps_root.as_deref().is_none_or(within)
        && roots.bridge_steamapps_root.as_deref().is_none_or(within))
    .then_some(roots)
}

/// `steambridge_uninstall` over the installed install and maintenance contexts (`NOT_READY` while either is
/// missing, before the shell's boot).
pub fn uninstall_op(_bridge: &BridgeCtx, args: &UninstallArgs) -> Result<Value, String> {
    let ictx = install::current().ok_or_else(|| NOT_READY.to_string())?;
    let mctx = super::current().ok_or_else(|| NOT_READY.to_string())?;
    uninstall_op_with(&ictx, &mctx, args)
}

/// [`uninstall_op`] over explicit contexts (a test's own).
pub fn uninstall_op_with(
    ictx: &InstallCtx,
    mctx: &MaintenanceCtx,
    args: &UninstallArgs,
) -> Result<Value, String> {
    if !args.within_bounds() {
        return Err(format!("{UNINSTALL_OP}:bad-args"));
    }
    if ictx.shutdown.token().is_cancelled() {
        return Err(SHUTTING_DOWN.to_string());
    }
    if ictx.platform != "darwin" {
        return Err(NOT_MACOS.to_string());
    }
    single_flight(FlightKind::Uninstall, &args.app_id, || {
        run(ictx, mctx, args)
    })
}

/// The flow, once the flight is led.
fn run(ictx: &InstallCtx, mctx: &MaintenanceCtx, args: &UninstallArgs) -> Result<Value, String> {
    // The last look before the bottle goes (T-cdj-02): it goes only when it holds nothing the user was not shown.
    let now = scan_bridge_bottle(&ictx.user_home, &args.app_id);
    if !args.bottle.contents.allows_deleting(&now) {
        log::warn!(
            "{UNINSTALL_OP}: refused for {} (contents-changed)",
            log_id(&args.app_id)
        );
        return Err(CONTENTS_CHANGED.to_string());
    }
    let answer = map_remove_reply(
        &args.app_id,
        ictx.engine.op(
            REMOVE_BRIDGE_OP,
            removal_request(&args.app_id, &args.removal),
        ),
    );
    let outcome = answer["outcome"].as_str().unwrap_or_default();
    if outcome == "removed" || outcome == "absent" {
        mctx.library
            .uninstall_observe(
                &args.app_id,
                OBSERVE_SOURCE,
                &args.observe.roots,
                args.observe.bridge_authoritative,
            )
            .map_err(|_| {
                log::warn!(
                    "{UNINSTALL_OP}: the observation failed for {}",
                    log_id(&args.app_id)
                );
                OBSERVE_FAILED.to_string()
            })?;
    }
    log::info!(
        "{UNINSTALL_OP}: {outcome} for {} ({})",
        log_id(&args.app_id),
        log_word(&answer, "reason")
    );
    Ok(answer)
}

/// The app id as a log line may carry it: digits only, else a word (the op accepts a non-numeric id so the engine's
/// name guard answers it, and that text is not for a log).
fn log_id(app_id: &str) -> &str {
    if !app_id.is_empty() && app_id.bytes().all(|b| b.is_ascii_digit()) {
        app_id
    } else {
        "<non-numeric>"
    }
}

fn unexpected() -> Value {
    json!({ "outcome": "error", "error": UNEXPECTED_REMOVE_REPLY })
}

/// Narrows the engine's `engine_bottle_remove_bridge` reply to the answer, as `mapRemoveBridgeReply` does: an
/// `Err` or an unreadable reply is the unexpected-reply error; `invalid` and `failed` are errors naming the
/// category word.
fn map_remove_reply(app_id: &str, reply: Result<Value, String>) -> Value {
    let Ok(reply) = reply else {
        return unexpected();
    };
    let Some(reply) = reply.as_object() else {
        return unexpected();
    };
    let reason = reply.get("reason").and_then(Value::as_str);
    match reply.get("outcome").and_then(Value::as_str) {
        Some(word @ ("removed" | "absent")) => json!({ "outcome": word }),
        Some("refused") => {
            let Some(reason) = reason else {
                return unexpected();
            };
            let mut out = json!({ "outcome": "refused", "reason": reason });
            if let Some(other) = reply.get("otherKey").and_then(Value::as_str) {
                out["otherKey"] = json!(other);
            }
            out
        }
        Some(outcome @ ("invalid" | "failed")) => json!({
            "outcome": "error",
            "error": format!(
                "Bottle removal for app {app_id} did not complete ({})",
                reason.unwrap_or(outcome)
            ),
        }),
        _ => unexpected(),
    }
}

#[cfg(test)]
mod tests {
    use super::super::test_fakes::MFake;
    use super::*;
    use crate::install::test_fakes::{bridge_ctx, Fake};
    use crate::ports::BridgeEngine;
    use std::path::Path;
    use std::sync::atomic::Ordering;
    use std::sync::mpsc::{channel, Receiver, Sender};
    use std::sync::{Arc, Mutex};
    use std::time::Duration;

    fn call(app: &str) -> Value {
        json!({
            "appId": app,
            "removal": {
                "knownInstalls": [{ "key": "gog:x", "path": "/Games/X" }],
                "selfKey": format!("steam:{app}"),
                "protectedRoots": ["/home/u", "/Games"],
                "protectedNames": ["Steam"]
            },
            "observe": {
                "roots": { "steamRoot": "/steam", "bridgeSteamappsRoot": "/bridge/steamapps" },
                "bridgeAuthoritative": false
            },
            "bottle": { "contents": { "found": [], "complete": true } }
        })
    }

    fn args(v: Value) -> UninstallArgs {
        serde_json::from_value(v).expect("a good payload decodes")
    }

    struct Rig {
        fake: Arc<Fake>,
        m: Arc<MFake>,
    }

    impl Rig {
        fn new(engine_answer: Result<Value, String>) -> Rig {
            let fake = Fake::new();
            *fake.engine_answer.lock().unwrap() = engine_answer;
            Rig {
                fake,
                m: MFake::new(),
            }
        }

        fn run(&self, platform: &'static str, app: &str) -> Result<Value, String> {
            uninstall_op_with(&self.fake.ctx(platform), &self.m.ctx(), &args(call(app)))
        }

        fn engine_count(&self) -> usize {
            self.fake.engine_calls.lock().unwrap().len()
        }
    }

    #[test]
    fn a_removed_bottle_runs_one_engine_call_and_one_observe_and_answers_removed() {
        let rig = Rig::new(Ok(json!({ "outcome": "removed" })));
        let out = rig.run("darwin", "800001").expect("answered");
        assert_eq!(out, json!({ "outcome": "removed" }));
        let calls = rig.fake.engine_calls.lock().unwrap().clone();
        assert_eq!(calls.len(), 1);
        assert_eq!(calls[0].0, "engine_bottle_remove_bridge");
        assert_eq!(
            calls[0].1,
            json!({
                "appId": "800001",
                "knownInstalls": [{ "key": "gog:x", "path": "/Games/X" }],
                "selfKey": "steam:800001",
                "protectedRoots": ["/home/u", "/Games"],
                "protectedNames": ["Steam"]
            })
        );
        let observes = rig.m.observes.lock().unwrap().clone();
        assert_eq!(
            observes,
            vec![(
                "800001".to_string(),
                "bridge".to_string(),
                json!({ "steamRoot": "/steam", "bridgeSteamappsRoot": "/bridge/steamapps" }),
                false
            )]
        );
    }

    #[test]
    fn the_engine_request_is_the_installs_request_and_never_names_a_bottle() {
        let rig = Rig::new(Ok(json!({ "outcome": "removed" })));
        rig.run("darwin", "800002").expect("answered");
        let request = rig.fake.engine_calls.lock().unwrap()[0].1.clone();
        let mut keys: Vec<&str> = request
            .as_object()
            .unwrap()
            .keys()
            .map(String::as_str)
            .collect();
        keys.sort_unstable();
        assert_eq!(
            keys,
            [
                "appId",
                "knownInstalls",
                "protectedNames",
                "protectedRoots",
                "selfKey"
            ]
        );
        let facts: RemovalFacts =
            serde_json::from_value(call("800002")["removal"].clone()).unwrap();
        assert_eq!(request, removal_request("800002", &facts));
    }

    #[test]
    fn an_absent_bottle_still_runs_the_observe_once() {
        let rig = Rig::new(Ok(json!({ "outcome": "absent" })));
        let out = rig.run("darwin", "800003").expect("answered");
        assert_eq!(out, json!({ "outcome": "absent" }));
        assert_eq!(rig.m.observe_count(), 1);
    }

    #[test]
    fn a_refused_removal_runs_no_observe_and_carries_its_reason_and_other_key() {
        let rig = Rig::new(Ok(
            json!({ "outcome": "refused", "reason": "other-store-game", "otherKey": "gog:x" }),
        ));
        let out = rig.run("darwin", "800004").expect("answered");
        assert_eq!(
            out,
            json!({ "outcome": "refused", "reason": "other-store-game", "otherKey": "gog:x" })
        );
        assert_eq!(rig.m.observe_count(), 0);
        let rig = Rig::new(Ok(json!({ "outcome": "refused", "reason": "protected" })));
        let out = rig.run("darwin", "800005").expect("answered");
        assert_eq!(out, json!({ "outcome": "refused", "reason": "protected" }));
        assert_eq!(rig.m.observe_count(), 0);
    }

    #[test]
    fn every_unreadable_or_failed_reply_is_an_error_and_runs_no_observe() {
        let cases: Vec<(Result<Value, String>, &str)> = vec![
            (
                Err("engine_bottle_remove_bridge:bad-args".to_string()),
                UNEXPECTED_REMOVE_REPLY,
            ),
            (Ok(json!("removed")), UNEXPECTED_REMOVE_REPLY),
            (Ok(json!(null)), UNEXPECTED_REMOVE_REPLY),
            (Ok(json!({})), UNEXPECTED_REMOVE_REPLY),
            (Ok(json!({ "outcome": "gone" })), UNEXPECTED_REMOVE_REPLY),
            (Ok(json!({ "outcome": 7 })), UNEXPECTED_REMOVE_REPLY),
            (Ok(json!({ "outcome": "refused" })), UNEXPECTED_REMOVE_REPLY),
            (
                Ok(json!({ "outcome": "invalid", "reason": "bad-app-id" })),
                "Bottle removal for app 800006 did not complete (bad-app-id)",
            ),
            (
                Ok(json!({ "outcome": "failed", "reason": "delete-failed" })),
                "Bottle removal for app 800006 did not complete (delete-failed)",
            ),
            (
                Ok(json!({ "outcome": "failed" })),
                "Bottle removal for app 800006 did not complete (failed)",
            ),
        ];
        for (reply, text) in cases {
            let rig = Rig::new(reply.clone());
            let out = rig.run("darwin", "800006").expect("answered");
            assert_eq!(
                out,
                json!({ "outcome": "error", "error": text }),
                "{reply:?}"
            );
            assert_eq!(rig.m.observe_count(), 0, "{reply:?}");
        }
    }

    #[test]
    fn a_non_numeric_app_id_reaches_the_engine_and_answers_its_error() {
        let rig = Rig::new(Ok(json!({ "outcome": "invalid", "reason": "bad-app-id" })));
        let out = rig.run("darwin", "7x").expect("answered");
        assert_eq!(
            out,
            json!({
                "outcome": "error",
                "error": "Bottle removal for app 7x did not complete (bad-app-id)"
            })
        );
        assert_eq!(rig.engine_count(), 1);
        assert_eq!(rig.m.observe_count(), 0);
    }

    #[test]
    fn an_observe_failure_answers_its_word() {
        let rig = Rig::new(Ok(json!({ "outcome": "removed" })));
        rig.m.observe_fails.store(true, Ordering::SeqCst);
        assert_eq!(rig.run("darwin", "800007"), Err(OBSERVE_FAILED.to_string()));
        assert_eq!(rig.m.observe_count(), 1);
    }

    #[test]
    fn off_macos_the_op_answers_not_macos_and_touches_nothing() {
        for platform in ["linux", "win32"] {
            let rig = Rig::new(Ok(json!({ "outcome": "removed" })));
            assert_eq!(rig.run(platform, "800008"), Err(NOT_MACOS.to_string()));
            assert_eq!(rig.engine_count(), 0);
            assert_eq!(rig.m.observe_count(), 0);
        }
        assert_eq!(NOT_MACOS, "steambridge_uninstall:not-macos");
    }

    #[test]
    fn after_shutdown_began_the_op_answers_shutting_down_and_touches_nothing() {
        use gamelib_core::shutdown::Shutdown;
        let rig = Rig::new(Ok(json!({ "outcome": "removed" })));
        let shutdown = Shutdown::new();
        assert!(shutdown.drain(Duration::ZERO).is_empty());
        let ictx = rig.fake.ctx_with("darwin", shutdown);
        assert_eq!(
            uninstall_op_with(&ictx, &rig.m.ctx(), &args(call("800009"))),
            Err(SHUTTING_DOWN.to_string())
        );
        assert_eq!(rig.engine_count(), 0);
        assert_eq!(rig.m.observe_count(), 0);
    }

    /// An engine that signals its first call, then blocks until released.
    struct GatedEngine {
        entered: Sender<()>,
        release: Mutex<Receiver<()>>,
        calls: std::sync::atomic::AtomicUsize,
    }

    impl BridgeEngine for GatedEngine {
        fn op(&self, _: &str, _: Value) -> Result<Value, String> {
            self.calls.fetch_add(1, Ordering::SeqCst);
            let _ = self.entered.send(());
            let _ = self
                .release
                .lock()
                .unwrap()
                .recv_timeout(Duration::from_secs(10));
            Ok(json!({ "outcome": "removed" }))
        }
    }

    #[test]
    fn a_second_uninstall_of_the_same_app_answers_busy_and_runs_nothing() {
        let fake = Fake::new();
        let m = MFake::new();
        let (entered_tx, entered_rx) = channel();
        let (release_tx, release_rx) = channel::<()>();
        let engine = Arc::new(GatedEngine {
            entered: entered_tx,
            release: Mutex::new(release_rx),
            calls: std::sync::atomic::AtomicUsize::new(0),
        });
        let mut ictx = fake.ctx("darwin");
        ictx.engine = engine.clone();
        let (ictx, mctx) = (Arc::new(ictx), Arc::new(m.ctx()));
        let leader = {
            let (ictx, mctx) = (ictx.clone(), mctx.clone());
            std::thread::spawn(move || uninstall_op_with(&ictx, &mctx, &args(call("800010"))))
        };
        entered_rx
            .recv_timeout(Duration::from_secs(10))
            .expect("the leader is inside the engine call");
        assert_eq!(
            uninstall_op_with(&ictx, &mctx, &args(call("800010"))),
            Err("steambridge_uninstall:busy".to_string())
        );
        // Another app is not held up by it.
        assert_eq!(engine.calls.load(Ordering::SeqCst), 1);
        release_tx.send(()).unwrap();
        assert_eq!(
            leader.join().expect("the leader returned"),
            Ok(json!({ "outcome": "removed" }))
        );
        assert_eq!(
            engine.calls.load(Ordering::SeqCst),
            1,
            "the refused call ran nothing"
        );
        assert_eq!(m.observe_count(), 1);
    }

    #[test]
    fn the_op_answers_not_ready_while_either_context_is_missing() {
        let _i = install::SLOT_TURN.lock().unwrap_or_else(|e| e.into_inner());
        let _m = super::super::SLOT_TURN
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        install::reset_for_test();
        super::super::reset_for_test();
        let bridge = bridge_ctx();
        let a = args(call("800011"));
        assert_eq!(uninstall_op(&bridge, &a), Err(NOT_READY.to_string()));
        let fake = Fake::new();
        install::install_for_test(Arc::new(fake.ctx("darwin")));
        assert_eq!(uninstall_op(&bridge, &a), Err(NOT_READY.to_string()));
        install::reset_for_test();
        super::super::install_for_test(Arc::new(MFake::new().ctx()));
        assert_eq!(uninstall_op(&bridge, &a), Err(NOT_READY.to_string()));
        super::super::reset_for_test();
        assert_eq!(fake.engine_calls.lock().unwrap().len(), 0);
    }

    #[test]
    fn a_planted_member_or_a_bad_shape_is_refused_and_a_bad_bound_fails_the_bounds() {
        let with = |path: &[&str], value: Value| {
            let mut v = call("800012");
            let mut slot = &mut v;
            for key in path {
                slot = &mut slot[*key];
            }
            *slot = value;
            v
        };
        let undecodable = vec![
            with(&["bottle"], json!("../x")),
            with(&["bottle"], json!(null)),
            with(&["bottle", "name"], json!("GameLibSteamBridge")),
            with(&["bottle", "contents", "path"], json!("/x")),
            with(&["bottle", "contents", "found"], json!("drive_c/A")),
            with(&["bottle", "contents", "complete"], json!("yes")),
            with(&["bottleName"], json!("GameLibSteamBridge")),
            with(&["removal", "bottle"], json!("x")),
            with(&["observe", "source"], json!("native")),
            with(&["observe", "bridgeAuthoritative"], json!("yes")),
            with(&["appId"], json!(800012)),
            with(&["observe"], json!(null)),
        ];
        for v in undecodable {
            assert!(
                serde_json::from_value::<UninstallArgs>(v.clone()).is_err(),
                "{v}"
            );
        }
        let mut missing = call("800012");
        missing.as_object_mut().unwrap().remove("observe");
        assert!(serde_json::from_value::<UninstallArgs>(missing).is_err());
        for v in [
            with(&["appId"], json!("9".repeat(ID_MAX + 1))),
            with(
                &["bottle", "contents", "found"],
                json!(vec!["drive_c/A"; 51]),
            ),
            with(&["bottle", "contents", "found"], json!(["p".repeat(1025)])),
            with(&["observe", "roots"], json!("/steam")),
            with(&["observe", "roots"], json!(["/steam"])),
            // 95.3 WR-01: roots the owner's observation would refuse are refused before the removal.
            with(&["observe", "roots"], json!({})),
            with(
                &["observe", "roots"],
                json!({ "steamRoot": "/steam", "extra": "x" }),
            ),
            with(&["observe", "roots"], json!({ "steamRoot": 1 })),
            with(
                &["observe", "roots"],
                json!({ "steamRoot": "p".repeat(MAX_PATH_LEN + 1) }),
            ),
            with(
                &["observe", "roots"],
                json!({ "steamRoot": "/steam", "bridgeSteamappsRoot": "p".repeat(MAX_PATH_LEN + 1) }),
            ),
            with(&["removal", "selfKey"], json!("k".repeat(4097))),
        ] {
            let a = args(v.clone());
            assert!(!a.within_bounds(), "{v}");
            let rig = Rig::new(Ok(json!({ "outcome": "removed" })));
            assert_eq!(
                uninstall_op_with(&rig.fake.ctx("darwin"), &rig.m.ctx(), &a),
                Err("steambridge_uninstall:bad-args".to_string())
            );
            assert_eq!(rig.engine_count(), 0);
        }
    }

    /// A temp home holding the app's bridge bottle with `folders` under its `drive_c`.
    fn bottle_home(app: &str, folders: &[&str]) -> tempfile::TempDir {
        let home = tempfile::tempdir().unwrap();
        let drive_c = gamelib_steaminstall::bridge_facts::bottle_dir(
            home.path(),
            &format!("GameLibSteamBridge-{app}"),
        )
        .join("drive_c");
        std::fs::create_dir_all(&drive_c).unwrap();
        for folder in folders {
            std::fs::create_dir_all(drive_c.join(folder)).unwrap();
            std::fs::write(drive_c.join(folder).join("a"), "x").unwrap();
        }
        home
    }

    /// Runs the op over `home` with `shown` as the report the user saw.
    fn run_over(
        app: &str,
        home: &Path,
        shown: &[&str],
        complete: bool,
    ) -> (Rig, Result<Value, String>) {
        let rig = Rig::new(Ok(json!({ "outcome": "removed" })));
        let mut ictx = rig.fake.ctx("darwin");
        ictx.user_home = home.to_path_buf();
        let found: Vec<String> = shown.iter().map(|name| format!("drive_c/{name}")).collect();
        let mut payload = call(app);
        payload["bottle"] = json!({ "contents": { "found": found, "complete": complete } });
        let answer = uninstall_op_with(&ictx, &rig.m.ctx(), &args(payload));
        (rig, answer)
    }

    #[test]
    fn a_bottle_holding_what_was_shown_or_less_goes_once() {
        for (app, shown) in [
            ("800020", &["A", "B"][..]),
            ("800021", &["A", "B", "Gone"][..]),
        ] {
            let home = bottle_home(app, &["A", "B"]);
            let (rig, answer) = run_over(app, home.path(), shown, true);
            assert_eq!(answer, Ok(json!({ "outcome": "removed" })), "{shown:?}");
            assert_eq!(rig.engine_count(), 1);
            assert_eq!(rig.m.observe_count(), 1);
        }
    }

    #[test]
    fn a_bottle_holding_more_than_was_shown_is_refused_with_nothing_touched() {
        for (app, shown) in [("800022", &["A"][..]), ("800023", &[][..])] {
            let home = bottle_home(app, &["A", "B"]);
            let (rig, answer) = run_over(app, home.path(), shown, true);
            assert_eq!(answer, Err(CONTENTS_CHANGED.to_string()), "{shown:?}");
            assert_eq!(rig.engine_count(), 0);
            assert_eq!(rig.m.observe_count(), 0);
        }
        assert_eq!(CONTENTS_CHANGED, "steambridge_uninstall:contents-changed");
    }

    #[test]
    fn a_complete_empty_bottle_goes_without_a_shown_report() {
        let home = bottle_home("800024", &[]);
        let (rig, answer) = run_over("800024", home.path(), &[], true);
        assert_eq!(answer, Ok(json!({ "outcome": "removed" })));
        assert_eq!(rig.engine_count(), 1);
    }

    #[test]
    fn a_log_line_names_only_a_digit_id() {
        assert_eq!(log_id("800001"), "800001");
        assert_eq!(log_id("7x"), "<non-numeric>");
        assert_eq!(log_id("/home/u/secret"), "<non-numeric>");
        assert_eq!(log_id(""), "<non-numeric>");
    }
}
