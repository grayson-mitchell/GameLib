//! The bridged launch session's wire ops (Phase 96.2-11, STM-04): `steambridge_session_stop`, the user's Stop, and
//! `steambridge_session_phase`, the phase query the TS sync readers of the monitor phase await once the bridge monitor is
//! Rust's (Pitfall 8). The `steambridge_launch` op is retired (97.3-17): a launch starts only through the in-process head.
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

use std::future::Future;
use std::path::PathBuf;
use std::sync::mpsc;

use serde::Deserialize;
use serde_json::{json, Value};

use super::stop::stop_session;
use super::SessionCtx;
use crate::ops::{decode, NOT_READY, SHUTTING_DOWN};

/// The op: the user's Stop of one app's bridged session.
pub const SESSION_STOP_OP: &str = "steambridge_session_stop";

/// The op: the phase of one app's live bridged session.
pub const SESSION_PHASE_OP: &str = "steambridge_session_phase";

/// The name [`installs_open`]'s runtime task goes by (it is no wire op).
const INSTALLS_OPEN: &str = "steambridge_installs_open";

/// What an op answers when the session runtime could not be built.
const SESSION_RUNTIME: &str = "steambridge:session-runtime";

fn bad_args(op: &str) -> String {
    format!("{op}:bad-args")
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
    if !crate::app_id::is_steam_app_id(&a.app_id) {
        return Err(bad_args(op));
    }
    Ok(a.app_id)
}

/// Runs `work` as a task of the session runtime and waits on this (the rustInvoke worker's) plain thread for its output.
/// A launch's own tasks (the wine child's exit, the monitor) are spawned beside this one, so they outlive the call (a
/// throwaway runtime built for the call would end them with it). `Err` carries the runtime's fixed word, or `<op>:panic`
/// when the task panicked or was dropped. Every wait inside `work` is bounded (the 60 s Steam wait, the 20 s READY wait,
/// the 300 s installers) and ends on shutdown.
fn run_on_session_runtime<T: Send + 'static>(
    op: &str,
    ctx: &SessionCtx,
    work: impl Future<Output = T> + Send + 'static,
) -> Result<T, String> {
    let tasks = ctx.tasks().ok_or_else(|| SESSION_RUNTIME.to_string())?;
    let (tx, rx) = mpsc::channel();
    tasks.spawn(async move {
        let _ = tx.send(work.await);
    });
    rx.recv().map_err(|_| format!("{op}:panic"))
}

/// `steambridge_session_stop`: the user's Stop of `appId`'s bridged session (the own-bottle stop, the helper, the flag and
/// the monitor). Answers `{ stopped }`, `false` when there was nothing of the bridge's to end. A payload that is not one
/// strict `{ appId }` object with a digits-only appId of at most ten answers `steambridge_session_stop:bad-args`; before the
/// session context is installed `steambridge:not-ready`; once shutdown began `steambridge:shutting-down`.
pub fn session_stop_op(args: &[Value]) -> Result<Value, String> {
    let app_id = decode_app_id(SESSION_STOP_OP, args)?;
    let ctx = super::current().ok_or_else(|| NOT_READY.to_string())?;
    if ctx.shutdown.token().is_cancelled() {
        return Err(SHUTTING_DOWN.to_string());
    }
    let task_ctx = ctx.clone();
    let outcome = run_on_session_runtime(SESSION_STOP_OP, &ctx, async move {
        stop_session(&task_ctx, &app_id).await
    })?;
    Ok(json!({ "stopped": outcome.stopped }))
}

/// `steambridge_session_phase`: answers `{ phase, launching }`. `phase` is `'starting'` or `'running'` for an app with a live
/// monitor-phase session and `null` for one with none (the TypeScript `getBottleProcessMonitorPhase` read: a session whose
/// launch has not reached its monitor reads `null`). `launching` is `true` while the launch head is running a Play of the app,
/// most of which is before any session exists: verify and update refuse on it (97.3 review CR-61). It is not folded into
/// `phase`, which the launch route reads as a live monitor. A payload that is not one strict `{ appId }` object with a digits-only appId of at
/// most ten answers `steambridge_session_phase:bad-args`; before the session context is installed
/// `steambridge:not-ready`; once shutdown began `steambridge:shutting-down`.
pub fn session_phase_op(args: &[Value]) -> Result<Value, String> {
    let app_id = decode_app_id(SESSION_PHASE_OP, args)?;
    phase_read(&app_id)
}

/// Whether anything of `app_id` is open among `installs` (game folders inside bottles), for the shell's removal of every
/// install (quick 261230-l5r), on a plain thread. It waits for the boot scan (at most its bound), then answers open for a
/// live monitor phase or a running launch, and otherwise [`super::adopt::any_open`] on the session runtime. `None` is
/// "cannot tell": no session context, shutdown, or a listing that failed. It starts no process of its own. Blocks.
pub fn installs_open(app_id: &str, installs: &[PathBuf]) -> Option<bool> {
    super::adopt::wait_for_boot_scan();
    installs_open_over(app_id, installs, phase_read(app_id))
}

/// [`installs_open`] over a phase read the caller made.
fn installs_open_over(
    app_id: &str,
    installs: &[PathBuf],
    phase: Result<Value, String>,
) -> Option<bool> {
    let phase = phase.ok()?;
    // Only a null phase that is not launching says nothing of the app is up.
    if !phase["phase"].is_null() || phase["launching"] != json!(false) {
        return Some(true);
    }
    let ctx = super::current()?;
    let task_ctx = ctx.clone();
    let app_id = app_id.to_string();
    let installs = installs.to_vec();
    run_on_session_runtime(INSTALLS_OPEN, &ctx, async move {
        super::adopt::any_open(&task_ctx, &app_id, &installs).await
    })
    .ok()
    .flatten()
}

/// What `steambridge_session_phase` answers for a validated app id, for the bridge orchestrator (98.3): the op's own
/// two reads, so the two never disagree.
pub fn phase_read(app_id: &str) -> Result<Value, String> {
    phase_over(app_id, crate::head::launching)
}

/// [`phase_read`] over a launch head the caller names.
fn phase_over(app_id: &str, launching: impl FnOnce(&str) -> bool) -> Result<Value, String> {
    let ctx = super::current().ok_or_else(|| NOT_READY.to_string())?;
    if ctx.shutdown.token().is_cancelled() {
        return Err(SHUTTING_DOWN.to_string());
    }
    // The head first: a run that settles between the two reads has put its session in the registry by then.
    let launching = launching(app_id);
    Ok(json!({ "phase": ctx.registry.monitor_phase(app_id), "launching": launching }))
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use gamelib_core::shutdown::Shutdown;

    use super::*;
    use crate::bottle::BottleFacts;
    use crate::ops::dispatch;
    use crate::ports::{BridgeCtx, BridgePaths, BridgeStore};
    use crate::session::launch::{decode_launch_input, launch, LaunchAnswer, LAUNCH_ERR_WORD};
    use crate::session::registry::Phase;
    use crate::session::{install_for_test, reset_for_test, slot_turn, SessionCtx};
    use serde_json::Map;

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
            Ok(json!({ "phase": null, "launching": false }))
        );
        assert!(ctx.registry.set_phase("206060", g, Phase::Starting));
        assert_eq!(
            session_phase_op(&phase_args("206060")),
            Ok(json!({ "phase": "starting", "launching": false }))
        );
        assert!(ctx.registry.set_phase("206060", g, Phase::Running));
        assert_eq!(
            session_phase_op(&phase_args("206060")),
            Ok(json!({ "phase": "running", "launching": false }))
        );
        // Another app's session is not this one's phase.
        assert_eq!(
            session_phase_op(&phase_args("2060600")),
            Ok(json!({ "phase": null, "launching": false }))
        );
        reset_for_test();
    }

    #[test]
    fn the_orchestrators_read_is_the_ops_own_and_a_running_head_is_launching() {
        let _turn = slot_turn();
        reset_for_test();
        assert_eq!(phase_read("206060"), Err(NOT_READY.to_string()));
        let shutdown = Shutdown::new();
        installed(shutdown.clone());
        assert_eq!(
            phase_read("206060"),
            Ok(json!({ "phase": null, "launching": false }))
        );
        assert_eq!(
            phase_read("206060"),
            session_phase_op(&phase_args("206060"))
        );
        assert_eq!(
            phase_over("206060", |app| app == "206060"),
            Ok(json!({ "phase": null, "launching": true }))
        );
        shutdown.token().cancel();
        assert_eq!(phase_read("206060"), Err(SHUTTING_DOWN.to_string()));
        reset_for_test();
    }

    #[test]
    fn an_app_with_no_session_answers_a_null_phase() {
        let _turn = slot_turn();
        installed(Shutdown::new());
        assert_eq!(
            session_phase_op(&phase_args("206060")),
            Ok(json!({ "phase": null, "launching": false }))
        );
        reset_for_test();
    }

    #[test]
    fn installs_open_cannot_tell_without_a_context_or_a_listing() {
        let _turn = slot_turn();
        reset_for_test();
        let game = PathBuf::from("/b/GameLibSteam/drive_c/steamapps/common/Game");
        assert_eq!(installs_open("206060", std::slice::from_ref(&game)), None);
        assert_eq!(installs_open("206060", &[]), None);

        // The default context's lister fails.
        installed(Shutdown::new());
        assert_eq!(installs_open("206060", &[game]), None);
        assert_eq!(installs_open("206060", &[]), Some(false));
        reset_for_test();
    }

    #[test]
    fn installs_open_is_open_for_any_phase_or_a_running_launch() {
        let _turn = slot_turn();
        installed(Shutdown::new());
        for (phase, launching) in [("starting", false), ("running", false), ("", true)] {
            let phase = match phase {
                "" => Value::Null,
                word => json!(word),
            };
            let read = Ok(json!({ "phase": phase, "launching": launching }));
            assert_eq!(installs_open_over("206060", &[], read), Some(true));
        }
        let idle = Ok(json!({ "phase": null, "launching": false }));
        assert_eq!(installs_open_over("206060", &[], idle), Some(false));
        let failed = Err(SHUTTING_DOWN.to_string());
        assert_eq!(installs_open_over("206060", &[], failed), None);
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
        assert_eq!(out, Ok(json!({ "phase": null, "launching": false })));
        // The registrant of the op is released on return; only the live session's own is left.
        assert_eq!(
            bridge.shutdown.drain(std::time::Duration::ZERO),
            vec!["steambridge-session"]
        );
        reset_for_test();
    }

    // ---- steambridge_launch and steambridge_session_stop ----

    use crate::session::ports::{WineChild, WineExit, WineLaunch, WineLaunchSpec};

    /// A wine port whose child starts at once and never ends: the game that is still running when the op returns.
    struct PendingWine;

    impl WineLaunch for PendingWine {
        fn spawn(&self, _spec: WineLaunchSpec) -> Result<WineChild, String> {
            Ok(WineChild {
                exit: Box::pin(std::future::pending::<WineExit>()),
            })
        }
    }

    /// The launch as the retired wire op ran it, kept as the tests' harness: the strict decode, the confinement to the
    /// context's home and app folder, then the session launch on the session runtime (97.3-17 retired the op itself; the
    /// head's `launch` port runs the same steps in process).
    fn launch_op(args: &[Value]) -> Result<Value, String> {
        let input = decode_launch_input(args)?;
        let ctx = crate::session::current().ok_or_else(|| NOT_READY.to_string())?;
        if !input.within_paths(&ctx.user_home, &ctx.app_folder) {
            return Err(format!("{LAUNCH_ERR_WORD}:bad-args"));
        }
        if ctx.shutdown.token().is_cancelled() {
            return Err(SHUTTING_DOWN.to_string());
        }
        let task_ctx = ctx.clone();
        let answer = run_on_session_runtime("steambridge_launch", &ctx, async move {
            launch(&task_ctx, input).await
        })?;
        Ok(launch_answer_json(&answer))
    }

    /// `steambridge_launch`'s reply: `{ started, generation?, helper? }`. `generation` is the session the launch began (absent
    /// when it refused before beginning one) and `helper` the ready helper's status word; nothing else, so no path, setting
    /// or secret leaves the crate (T-96.2-27).
    fn launch_answer_json(answer: &LaunchAnswer) -> Value {
        let mut out = Map::new();
        out.insert("started".to_string(), json!(answer.started));
        if let Some(generation) = answer.generation {
            out.insert("generation".to_string(), json!(generation.value()));
        }
        if let Some(helper) = answer.helper {
            out.insert("helper".to_string(), json!(helper));
        }
        Value::Object(out)
    }

    /// A well-formed launch payload with no helper and no install root (so no monitor), `edit` applied.
    fn launch_args(edit: impl FnOnce(&mut Value)) -> Vec<Value> {
        let mut value = json!({
            "appId": "206060",
            "offline": false,
            "title": "Launch Fixture",
            "exePath": "/bottle/drive_c/Game/Fixture.exe",
            "installRoot": null,
            "helper": null,
            "settings": {
                "wineVersion": {
                    "bin": "/cx/bin/wine",
                    "name": "CrossOver",
                    "type": "crossover",
                    "wineserver": "/cx/bin/wineserver"
                },
                "enviromentOptions": [],
                "wineCrossoverBottle": "GameLibSteamBridge-206060"
            },
            "redistSettings": {},
            "commandParts": ["/bottle/drive_c/Game/Fixture.exe"],
            "startFolder": "/bottle/drive_c/Game",
            "facts": {},
            "arms": { "withoutSteam": false, "drm": false, "overlay": false },
            "wineLog": null,
            "overlayShimLines": []
        });
        edit(&mut value);
        vec![value]
    }

    fn stop_args(app_id: &str) -> Vec<Value> {
        vec![json!({ "appId": app_id })]
    }

    #[test]
    fn a_launch_answers_started_at_the_spawn_and_a_stop_ends_it() {
        let _turn = slot_turn();
        let shutdown = Shutdown::new();
        let ctx = Arc::new(SessionCtx::new(shutdown.clone()).with_wine(Arc::new(PendingWine)));
        install_for_test(ctx.clone());

        let out = launch_op(&launch_args(|_| {})).expect("the launch answers");
        let object = out.as_object().expect("an object");
        assert_eq!(object.get("started"), Some(&json!(true)));
        let generation = object
            .get("generation")
            .and_then(Value::as_u64)
            .expect("the session's generation");
        // No helper in the input, so no status word; and nothing but the two members leaves the crate.
        let mut keys: Vec<&str> = object.keys().map(String::as_str).collect();
        keys.sort_unstable();
        assert_eq!(keys, vec!["generation", "started"]);
        assert_eq!(
            ctx.registry.generation_of("206060").map(|g| g.value()),
            Some(generation),
            "the answer names the live session"
        );

        // The game is still running (its child never ends); the Stop ends the session, once.
        assert_eq!(
            session_stop_op(&stop_args("206060")),
            Ok(json!({ "stopped": true }))
        );
        assert_eq!(
            session_stop_op(&stop_args("206060")),
            Ok(json!({ "stopped": false }))
        );
        // Let the wine child's watcher task end.
        shutdown.token().cancel();
        reset_for_test();
    }

    #[test]
    fn a_launch_that_cannot_spawn_answers_not_started_with_its_generation() {
        let _turn = slot_turn();
        let shutdown = Shutdown::new();
        // No wine port: the spawn is refused with a fixed word.
        let ctx = installed(shutdown.clone());
        let out = launch_op(&launch_args(|_| {})).expect("the launch answers");
        assert_eq!(out["started"], json!(false));
        assert!(out["generation"].as_u64().is_some(), "{out}");
        assert!(out.get("helper").is_none(), "{out}");
        assert_eq!(
            ctx.registry.phase("206060"),
            None,
            "a launch that did not start leaves no session"
        );
        shutdown.token().cancel();
        reset_for_test();
    }

    #[test]
    fn a_malformed_launch_or_stop_answers_bad_args_with_or_without_a_context() {
        let _turn = slot_turn();
        let launch_bad = Err("steambridge_launch:bad-args".to_string());
        let stop_bad = Err("steambridge_session_stop:bad-args".to_string());
        let launches: Vec<Vec<Value>> = vec![
            vec![],
            vec![Value::Null],
            vec![json!("206060")],
            vec![json!({})],
            launch_args(|v| v["extra"] = json!(1)),
            launch_args(|v| v["appId"] = json!("2060x")),
            launch_args(|v| v["appId"] = json!(206060)),
            launch_args(|v| v["title"] = json!("t".repeat(513))),
            launch_args(|v| v["commandParts"] = json!(vec!["a"; 257])),
            launch_args(|v| v["arms"]["extra"] = json!(true)),
            launch_args(|v| {
                v["helper"] =
                    json!({ "shimPaths": vec!["/a"; 9], "fixLines": [], "interfaceVersions": [] })
            }),
            launch_args(|v| v["overlayShimLines"] = json!(vec!["x"; 65])),
        ];
        let stops: Vec<Vec<Value>> = vec![
            vec![],
            vec![json!({})],
            vec![json!({ "appId": 7 })],
            vec![json!({ "appId": "206060", "extra": 1 })],
            vec![json!({ "appId": "206x60" })],
            vec![json!({ "appId": "12345678901" })],
        ];
        for context in [false, true] {
            reset_for_test();
            if context {
                installed(Shutdown::new());
            }
            for args in &launches {
                assert_eq!(launch_op(args), launch_bad, "{args:?}");
            }
            for args in &stops {
                assert_eq!(session_stop_op(args), stop_bad, "{args:?}");
            }
        }
        reset_for_test();
    }

    #[test]
    fn a_foreign_bottle_prefix_or_wine_log_answers_bad_args_before_any_session_begins() {
        let _turn = slot_turn();
        let shutdown = Shutdown::new();
        let dir = tempfile::tempdir().expect("temp dir");
        let (app_folder, home) = (dir.path().join("app"), dir.path().join("home"));
        for root in crate::head::wine_log::trace_roots(&app_folder) {
            std::fs::create_dir_all(root).unwrap();
        }
        let ctx = Arc::new(
            SessionCtx::new(shutdown.clone())
                .with_wine(Arc::new(PendingWine))
                .with_app_folder(app_folder.clone())
                .with_user_home(home.clone()),
        );
        install_for_test(ctx.clone());
        let bad = Err("steambridge_launch:bad-args".to_string());
        let own = crate::head::wine_log::drm_wine_log_path(&app_folder, "206060", 5).unwrap();
        let own_prefix =
            gamelib_steaminstall::bridge_facts::bottle_dir(&home, "GameLibSteamBridge-206060");
        let other_prefix =
            gamelib_steaminstall::bridge_facts::bottle_dir(&home, "GameLibSteamBridge-1");
        let refused = [
            launch_args(|v| v["settings"]["wineCrossoverBottle"] = json!("GameLibSteamBridge-1")),
            // On a prefix-reading wine the prefix must be the game's own bottle folder (on CrossOver it is inert).
            launch_args(|v| {
                v["settings"]["wineVersion"]["type"] = json!("wine");
                v["settings"]["winePrefix"] = json!("/tmp/other-prefix");
            }),
            launch_args(|v| v["settings"]["wineVersion"]["type"] = json!("wine")),
            launch_args(|v| {
                v["settings"]["wineVersion"]["type"] = json!("proton");
                v["settings"]["winePrefix"] = json!(other_prefix.to_string_lossy());
            }),
            launch_args(|v| {
                v["settings"]["wineVersion"]["type"] = json!("toolkit");
                v["settings"]["winePrefix"] = json!(format!(
                    "{}/../GameLibSteamBridge-1",
                    own_prefix.to_string_lossy()
                ));
            }),
            launch_args(|v| v["wineLog"] = json!({ "path": "/tmp/206060-5.wine.log" })),
            launch_args(|v| {
                let outside = dir.path().join("206060-5.wine.log");
                v["wineLog"] = json!({ "path": outside.to_string_lossy() });
            }),
        ];
        for args in &refused {
            assert_eq!(launch_op(args), bad, "{args:?}");
            assert_eq!(
                ctx.registry.generation_of("206060"),
                None,
                "no session began"
            );
        }
        // The TS-built shape: the game's own bottle, its own folder as the prefix, a log in a trace root.
        let out = launch_op(&launch_args(|v| {
            v["settings"]["winePrefix"] = json!(own_prefix.to_string_lossy());
            v["wineLog"] = json!({ "path": own.to_string_lossy() });
        }))
        .expect("the launch answers");
        assert_eq!(out["started"], json!(true));
        // The Staging-fallback and DRM raw shape: a prefix-reading wine whose prefix is the game's own bottle folder.
        let out = launch_op(&launch_args(|v| {
            v["settings"]["wineVersion"]["type"] = json!("wine");
            v["settings"]["winePrefix"] = json!(own_prefix.to_string_lossy());
        }))
        .expect("the launch answers");
        assert_eq!(out["started"], json!(true));
        shutdown.token().cancel();
        reset_for_test();
    }

    /// CR-01 (97-12): the TypeScript stock shape on the CrossOver arm carries the stored global `winePrefix` (the factory
    /// shared prefix `config.getSettings()` records); no wine reads it there (CX_BOTTLE selects the bottle), so the launch
    /// starts instead of answering `bad-args`.
    #[test]
    fn the_stock_crossover_shape_with_a_stored_global_wine_prefix_starts() {
        let _turn = slot_turn();
        let shutdown = Shutdown::new();
        let dir = tempfile::tempdir().expect("temp dir");
        let (app_folder, home) = (dir.path().join("app"), dir.path().join("home"));
        let ctx = Arc::new(
            SessionCtx::new(shutdown.clone())
                .with_wine(Arc::new(PendingWine))
                .with_app_folder(app_folder)
                .with_user_home(home.clone()),
        );
        install_for_test(ctx.clone());
        let global_prefix = home.join("Games/GameLib/Prefixes/shared");
        let out = launch_op(&launch_args(|v| {
            v["settings"]["winePrefix"] = json!(global_prefix.to_string_lossy());
        }))
        .expect("the launch answers");
        assert_eq!(out["started"], json!(true));
        shutdown.token().cancel();
        reset_for_test();
    }

    #[test]
    fn a_stop_with_nothing_running_answers_false_and_the_ops_wait_for_the_boot() {
        let _turn = slot_turn();
        reset_for_test();
        let not_ready = Err(NOT_READY.to_string());
        assert_eq!(launch_op(&launch_args(|_| {})), not_ready);
        assert_eq!(session_stop_op(&stop_args("206060")), not_ready);

        installed(Shutdown::new());
        assert_eq!(
            session_stop_op(&stop_args("206060")),
            Ok(json!({ "stopped": false }))
        );
        reset_for_test();
    }

    #[test]
    fn once_shutdown_began_the_launch_and_stop_answer_shutting_down_and_do_nothing() {
        let _turn = slot_turn();
        let shutdown = Shutdown::new();
        let ctx = installed(shutdown.clone());
        shutdown.token().cancel();
        let down = Err(SHUTTING_DOWN.to_string());
        assert_eq!(launch_op(&launch_args(|_| {})), down);
        assert_eq!(session_stop_op(&stop_args("206060")), down);
        assert_eq!(
            ctx.registry.phase("206060"),
            None,
            "the launch began no session"
        );
        reset_for_test();
    }

    #[test]
    fn the_dispatcher_routes_the_session_ops() {
        let _turn = slot_turn();
        let shutdown = Shutdown::new();
        let ctx = Arc::new(SessionCtx::new(shutdown.clone()).with_wine(Arc::new(PendingWine)));
        install_for_test(ctx.clone());
        let bridge = bridge_ctx(shutdown.clone());

        let launched = launch_op(&launch_args(|_| {})).expect("launches");
        assert_eq!(launched["started"], json!(true));
        assert_eq!(
            dispatch(SESSION_PHASE_OP, Some(&bridge), &phase_args("206060")),
            Ok(json!({ "phase": null, "launching": false })),
            "a launch with no monitor has no monitor phase"
        );
        assert_eq!(
            dispatch(SESSION_STOP_OP, Some(&bridge), &stop_args("206060")),
            Ok(json!({ "stopped": true }))
        );
        shutdown.token().cancel();
        reset_for_test();
    }
}
