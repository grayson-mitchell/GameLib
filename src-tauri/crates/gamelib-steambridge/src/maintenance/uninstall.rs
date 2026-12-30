//! The bridge uninstall op (95.3-07, STM-03): the Rust twin of `uninstallBridgeGame` (`uninstallBridge.ts`) over
//! `removePerGameBridgeBottle` (`bridgeBottleLifecycle.ts`), the tracer for the maintenance path.
//!
//! The flow, in the TypeScript order:
//!
//! 0. with `bottle.keep` (quick 261231-cdj) the bottle stays: an open game answers [`GAME_RUNNING`], one that
//!    cannot be told [`CHECK_FAILED`], else only the game goes through [`remove_only_the_game`] ([`UNVERIFIED`] when
//!    it was not cleared, [`UNFINISHED`] over an unfinished download or update, [`DELETE_FAILED`] when a delete
//!    failed part-way) and step 2 follows;
//!    otherwise the bottle is scanned (`scan_bridge_bottle`) and compared with the report the user saw
//!    (`bottle.contents`). A bottle that holds more answers [`CONTENTS_CHANGED`] with nothing called;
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

use std::path::PathBuf;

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
use crate::session::ops::installs_open;

use super::remove_all::{remove_only_the_game, GameGone, GameStays};
use super::MaintenanceCtx;

/// `steambridge_uninstall`'s channel name.
pub const UNINSTALL_OP: &str = "steambridge_uninstall";

/// What the op answers off macOS: it touched nothing.
pub const NOT_MACOS: &str = "steambridge_uninstall:not-macos";

/// What the op answers when the owner's observation failed after a removed or absent bottle.
pub const OBSERVE_FAILED: &str = "steambridge_uninstall:observe-failed";

/// What the op answers when the bottle holds something the user was not shown: it removed nothing.
pub const CONTENTS_CHANGED: &str = "steambridge_uninstall:contents-changed";

/// What the op answers when the bottle is kept and the game is open: it removed nothing.
pub const GAME_RUNNING: &str = "steambridge_uninstall:running";

/// What the op answers when the bottle is kept and whether the game is open cannot be told: it removed nothing.
pub const CHECK_FAILED: &str = "steambridge_uninstall:check-failed";

/// What the op answers when the bottle is kept and the game's folder was not cleared for removal: it removed
/// nothing.
pub const UNVERIFIED: &str = "steambridge_uninstall:unverified";

/// What the op answers when the bottle is kept and the game has an unfinished download or update: it removed
/// nothing.
pub const UNFINISHED: &str = "steambridge_uninstall:unfinished";

/// What the op answers when the bottle is kept and a delete failed part-way: some of the game's files are gone.
pub const DELETE_FAILED: &str = "steambridge_uninstall:delete-failed";

/// Whether anything of the app is open among these game folders inside bottles; `None` is "cannot tell"
/// ([`installs_open`]). The op is handed it, because it reads process-wide state.
pub type OpenCheck<'a> = &'a dyn Fn(&str, &[PathBuf]) -> Option<bool>;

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
    /// The user turned the box's switch off: only the game goes, and the bottle stays with everything else in it.
    pub keep: bool,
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
    uninstall_op_with(&ictx, &mctx, &installs_open, args)
}

/// [`uninstall_op`] over explicit contexts (a test's own).
pub fn uninstall_op_with(
    ictx: &InstallCtx,
    mctx: &MaintenanceCtx,
    open: OpenCheck,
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
        run(ictx, mctx, open, args)
    })
}

/// The flow, once the flight is led.
fn run(
    ictx: &InstallCtx,
    mctx: &MaintenanceCtx,
    open: OpenCheck,
    args: &UninstallArgs,
) -> Result<Value, String> {
    let answer = if args.bottle.keep {
        remove_the_game(ictx, mctx, open, args)?
    } else {
        remove_the_bottle(ictx, args)?
    };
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

/// Removes the whole per-game bottle through the engine, when it holds nothing the user was not shown.
fn remove_the_bottle(ictx: &InstallCtx, args: &UninstallArgs) -> Result<Value, String> {
    // The last look before the bottle goes (T-cdj-02).
    let now = scan_bridge_bottle(&ictx.user_home, &args.app_id);
    if !args.bottle.contents.allows_deleting(&now) {
        log::warn!(
            "{UNINSTALL_OP}: refused for {} (contents-changed)",
            log_id(&args.app_id)
        );
        return Err(CONTENTS_CHANGED.to_string());
    }
    Ok(map_remove_reply(
        &args.app_id,
        ictx.engine.op(
            REMOVE_BRIDGE_OP,
            removal_request(&args.app_id, &args.removal),
        ),
    ))
}

/// Removes only the game, for a user who keeps the bottle: nothing in it is scanned because nothing else goes. The
/// engine is not asked, so nothing stops the wineserver, and an open game is refused here instead.
fn remove_the_game(
    ictx: &InstallCtx,
    mctx: &MaintenanceCtx,
    open: OpenCheck,
    args: &UninstallArgs,
) -> Result<Value, String> {
    let gone = remove_only_the_game(
        ictx,
        mctx,
        &args.app_id,
        &args.removal,
        &args.observe.roots,
        |folder| match open(&args.app_id, &[folder.to_path_buf()]) {
            Some(false) => Ok(()),
            Some(true) => Err(GAME_RUNNING),
            None => Err(CHECK_FAILED),
        },
    );
    let word = match gone {
        Ok(GameGone::Removed) => return Ok(json!({ "outcome": "removed" })),
        Ok(GameGone::Absent) => return Ok(json!({ "outcome": "absent" })),
        Err(GameStays::Gate(word)) => word,
        Err(GameStays::Unverified) => UNVERIFIED,
        Err(GameStays::Unfinished) => UNFINISHED,
        Err(GameStays::PartlyRemoved) => DELETE_FAILED,
    };
    let what = if word == DELETE_FAILED {
        "the game was only partly removed"
    } else {
        "nothing was removed"
    };
    log::warn!(
        "{UNINSTALL_OP}: {what} for {} ({})",
        log_id(&args.app_id),
        word.rsplit(':').next().unwrap_or_default()
    );
    Err(word.to_string())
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
    use crate::install::ports::InstallPollOps;
    use crate::install::test_fakes::{
        bridge_ctx, bridge_steamapps, home_with_game, write_manifest, DiskPoll, Fake,
    };
    use crate::ports::BridgeEngine;
    use std::path::{Path, PathBuf};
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
            "bottle": { "contents": { "found": [], "complete": true }, "keep": false }
        })
    }

    fn args(v: Value) -> UninstallArgs {
        serde_json::from_value(v).expect("a good payload decodes")
    }

    /// The open check of a run that must not ask it.
    fn never_asked(_: &str, _: &[PathBuf]) -> Option<bool> {
        panic!("only a run that keeps the bottle asks whether the game is open")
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
            let ictx = self.fake.ctx(platform);
            uninstall_op_with(&ictx, &self.m.ctx(), &never_asked, &args(call(app)))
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
            uninstall_op_with(&ictx, &rig.m.ctx(), &never_asked, &args(call("800009"))),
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
            std::thread::spawn(move || {
                uninstall_op_with(&ictx, &mctx, &never_asked, &args(call("800010")))
            })
        };
        entered_rx
            .recv_timeout(Duration::from_secs(10))
            .expect("the leader is inside the engine call");
        assert_eq!(
            uninstall_op_with(&ictx, &mctx, &never_asked, &args(call("800010"))),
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
                uninstall_op_with(&rig.fake.ctx("darwin"), &rig.m.ctx(), &never_asked, &a),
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
        payload["bottle"] = json!({
            "contents": { "found": found, "complete": complete }, "keep": false
        });
        let answer = uninstall_op_with(&ictx, &rig.m.ctx(), &never_asked, &args(payload));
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

    /// What a run that keeps the bottle came to, over a real temp home.
    struct Kept {
        answer: Result<Value, String>,
        rig: Rig,
        poll: Arc<DiskPoll>,
        asked: Vec<(String, Vec<PathBuf>)>,
    }

    /// Runs the op with `keep` over `home`, the open check answering `open`.
    fn keep_over(app: &str, home: &Path, open: Option<bool>, mctx_safety: Option<&str>) -> Kept {
        let rig = Rig::new(Ok(json!({ "outcome": "removed" })));
        let poll = Arc::new(DiskPoll::default());
        let mut ictx = rig.fake.ctx("darwin");
        ictx.user_home = home.to_path_buf();
        ictx.poll = poll.clone();
        let mut mctx = rig.m.ctx();
        if let Some(reason) = mctx_safety {
            mctx.safety = Arc::new(Refusing(reason.to_string()));
        }
        let mut payload = call(app);
        payload["bottle"]["keep"] = json!(true);
        payload["observe"]["roots"]["bridgeSteamappsRoot"] = json!(bridge_steamapps(home, app));
        let asked = Mutex::new(Vec::new());
        let check = |app: &str, installs: &[PathBuf]| {
            asked
                .lock()
                .unwrap()
                .push((app.to_string(), installs.to_vec()));
            open
        };
        let answer = uninstall_op_with(&ictx, &mctx, &check, &args(payload));
        let asked = asked.into_inner().unwrap();
        Kept {
            answer,
            rig,
            poll,
            asked,
        }
    }

    /// A safety check that clears nothing.
    struct Refusing(String);

    impl gamelib_steaminstall::ports::SafetyOps for Refusing {
        fn op(&self, _: &str, _: Value) -> Result<Value, String> {
            Ok(json!({
                "overall": "no",
                "items": [{ "id": "copy", "verdict": "no", "reason": self.0 }]
            }))
        }
    }

    /// The game's folder, its manifest and the other folder of [`home_with_game`], as they are on disk.
    fn on_disk(home: &Path, app: &str) -> (bool, bool, bool) {
        let steamapps = bridge_steamapps(home, app);
        let drive_c = gamelib_steaminstall::bridge_facts::bottle_dir(
            home,
            &format!("GameLibSteamBridge-{app}"),
        )
        .join("drive_c");
        (
            steamapps.join("common/Hoard").exists(),
            steamapps.join(format!("appmanifest_{app}.acf")).exists(),
            drive_c.join("Games/a").exists(),
        )
    }

    #[test]
    fn keeping_the_bottle_removes_only_the_game_and_observes() {
        // The shown report is empty and the bottle holds more: keeping does not look, nothing but the game goes.
        let home = home_with_game("800030", &["Games"]);
        let kept = keep_over("800030", home.path(), Some(false), None);
        assert_eq!(kept.answer, Ok(json!({ "outcome": "removed" })));
        assert_eq!(on_disk(home.path(), "800030"), (false, false, true));
        assert_eq!(kept.poll.sources("steampoll_acf_remove_copy"), ["bridge"]);
        assert_eq!(kept.rig.engine_count(), 0, "the bottle is never removed");
        let observes = kept.rig.m.observes.lock().unwrap().clone();
        assert_eq!(observes.len(), 1);
        assert_eq!(observes[0].1, "bridge");
        let folder = bridge_steamapps(home.path(), "800030").join("common/Hoard");
        assert_eq!(kept.asked, vec![("800030".to_string(), vec![folder])]);
    }

    #[test]
    fn keeping_the_bottle_of_a_game_that_is_gone_answers_absent_and_still_observes() {
        let home = home_with_game("800031", &["Games"]);
        let steamapps = bridge_steamapps(home.path(), "800031");
        std::fs::remove_file(steamapps.join("appmanifest_800031.acf")).unwrap();
        let kept = keep_over("800031", home.path(), Some(false), None);
        assert_eq!(kept.answer, Ok(json!({ "outcome": "absent" })));
        assert!(kept.poll.sources("steampoll_acf_remove_copy").is_empty());
        assert_eq!(kept.rig.engine_count(), 0);
        assert_eq!(kept.rig.m.observe_count(), 1);
    }

    #[test]
    fn an_open_game_or_one_that_cannot_be_told_keeps_everything() {
        for (app, open, word) in [
            ("800032", Some(true), GAME_RUNNING),
            ("800033", None, CHECK_FAILED),
        ] {
            let home = home_with_game(app, &["Games"]);
            let kept = keep_over(app, home.path(), open, None);
            assert_eq!(kept.answer, Err(word.to_string()));
            assert_eq!(on_disk(home.path(), app), (true, true, true));
            assert!(kept.poll.sources("steampoll_acf_remove_copy").is_empty());
            assert_eq!(kept.rig.engine_count(), 0);
            assert_eq!(kept.rig.m.observe_count(), 0);
        }
        assert_eq!(GAME_RUNNING, "steambridge_uninstall:running");
        assert_eq!(CHECK_FAILED, "steambridge_uninstall:check-failed");
        assert_eq!(UNVERIFIED, "steambridge_uninstall:unverified");
    }

    #[test]
    fn a_game_that_is_not_cleared_for_removal_stays_with_one_word() {
        // A state that is no number, a folder the remover refuses, and a refusing safety check.
        for (app, installdir, flags, safety) in [
            ("800035", "Hoard", "x", None),
            ("800036", "Hoard/inner", "4", None),
            ("800037", "Hoard", "4", Some("protected")),
        ] {
            let home = home_with_game(app, &["Games"]);
            let steamapps = bridge_steamapps(home.path(), app);
            std::fs::create_dir_all(steamapps.join("common").join(installdir)).unwrap();
            write_manifest(&steamapps, app, installdir, flags);
            let kept = keep_over(app, home.path(), Some(false), safety);
            assert_eq!(kept.answer, Err(UNVERIFIED.to_string()), "{app}");
            assert_eq!(on_disk(home.path(), app), (true, true, true), "{app}");
            assert_eq!(kept.rig.engine_count(), 0, "{app}");
            assert_eq!(kept.rig.m.observe_count(), 0, "{app}");
        }
    }

    /// Keeping the bottle over `home` removed nothing and answered `word`.
    fn stayed(app: &str, home: &Path, word: &str) {
        let kept = keep_over(app, home, Some(false), None);
        assert_eq!(kept.answer, Err(word.to_string()), "{app}");
        assert_eq!(on_disk(home, app), (true, true, true), "{app}");
        assert_eq!(kept.rig.engine_count(), 0, "{app}");
        assert_eq!(kept.rig.m.observe_count(), 0, "{app}");
    }

    /// IN-02: an unfinished update or download says so, not that the folder is unsafe.
    #[test]
    fn a_game_with_an_unfinished_update_stays_with_its_own_word() {
        let home = home_with_game("800034", &["Games"]);
        write_manifest(
            &bridge_steamapps(home.path(), "800034"),
            "800034",
            "Hoard",
            "1026",
        );
        stayed("800034", home.path(), "steambridge_uninstall:unfinished");
    }

    /// WR-01, WR-06: a manifest that does not parse reads as absent. The game is not reported gone for it.
    #[test]
    fn a_game_behind_an_empty_or_damaged_manifest_is_not_reported_gone() {
        for (app, text) in [("800039", ""), ("800040", "not a manifest {{{")] {
            let home = home_with_game(app, &["Games"]);
            std::fs::write(
                bridge_steamapps(home.path(), app).join(format!("appmanifest_{app}.acf")),
                text,
            )
            .unwrap();
            stayed(app, home.path(), UNVERIFIED);
        }
    }

    /// Reads the game as installed and has the remover answer that it found none.
    struct RemoverFindsNone(DiskPoll);

    impl InstallPollOps for RemoverFindsNone {
        fn op(&self, op: &str, args: Value) -> Result<Value, String> {
            match op {
                "steampoll_acf_remove_copy" => Ok(json!({ "status": "absent" })),
                _ => self.0.op(op, args),
            }
        }
    }

    /// WR-01, the same weak answer one step later: a remover that finds nothing while the manifest is there.
    #[test]
    fn a_remover_that_finds_no_game_while_its_manifest_is_there_is_not_believed() {
        let home = home_with_game("800041", &[]);
        let rig = Rig::new(Ok(json!({ "outcome": "removed" })));
        let mut ictx = rig.fake.ctx("darwin");
        ictx.user_home = home.path().to_path_buf();
        ictx.poll = Arc::new(RemoverFindsNone(DiskPoll::default()));
        let mut payload = call("800041");
        payload["bottle"]["keep"] = json!(true);
        payload["observe"]["roots"]["bridgeSteamappsRoot"] =
            json!(bridge_steamapps(home.path(), "800041"));
        let open = |_: &str, _: &[PathBuf]| Some(false);
        let answer = uninstall_op_with(&ictx, &rig.m.ctx(), &open, &args(payload));
        assert_eq!(answer, Err(UNVERIFIED.to_string()));
        assert_eq!(rig.m.observe_count(), 0);
    }

    /// WR-02: a removal that stopped part-way has its own word, because files are gone.
    #[cfg(unix)]
    #[test]
    fn a_game_that_could_only_partly_be_removed_says_so() {
        use std::os::unix::fs::PermissionsExt;
        let home = home_with_game("800042", &["Games"]);
        let locked = bridge_steamapps(home.path(), "800042").join("common/Hoard/locked");
        std::fs::create_dir(&locked).unwrap();
        std::fs::write(locked.join("stuck"), "x").unwrap();
        std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o500)).unwrap();
        // Root removes from any folder, so there is nothing to test as root.
        if std::fs::write(locked.join("probe"), "x").is_err() {
            stayed("800042", home.path(), "steambridge_uninstall:delete-failed");
        }
        std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o700)).unwrap();
    }

    #[test]
    fn keeping_without_a_resolved_bridge_root_removes_nothing() {
        let home = home_with_game("800038", &[]);
        let rig = Rig::new(Ok(json!({ "outcome": "removed" })));
        let mut ictx = rig.fake.ctx("darwin");
        ictx.user_home = home.path().to_path_buf();
        ictx.poll = Arc::new(DiskPoll::default());
        let mut payload = call("800038");
        payload["bottle"]["keep"] = json!(true);
        payload["observe"]["roots"] = json!({ "steamRoot": "/steam" });
        let open = |_: &str, _: &[PathBuf]| Some(false);
        let answer = uninstall_op_with(&ictx, &rig.m.ctx(), &open, &args(payload));
        assert_eq!(answer, Err(UNVERIFIED.to_string()));
        assert_eq!(rig.engine_count(), 0);
        assert_eq!(rig.m.observe_count(), 0);
    }

    #[test]
    fn a_log_line_names_only_a_digit_id() {
        assert_eq!(log_id("800001"), "800001");
        assert_eq!(log_id("7x"), "<non-numeric>");
        assert_eq!(log_id("/home/u/secret"), "<non-numeric>");
        assert_eq!(log_id(""), "<non-numeric>");
    }
}
