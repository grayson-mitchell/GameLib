//! Stop, the deadline kill and the two end-of-session kills (96.1-03): the Rust port of
//! `stopPerGameBridgeBottle`, `killBridgeBottleWineServer`, `endPerGameBridgeBottleSession` and
//! `endPerGameBridgeBottleSessionWith`.
//!
//! All four end in [`session_end::kill_and_reap`], the one session end (OD-1): they differ only in the checks that
//! come before it and in which wineserver the caller's facts let it choose.
//!
//! | op                      | checks, in order                                          | wineserver                       | bound            |
//! | ----------------------- | --------------------------------------------------------- | -------------------------------- | ---------------- |
//! | [`stop`]                | guard, directory exists                                   | DRM, registered, CrossOver       | none (engine cap) |
//! | [`kill`]                | guard                                                     | DRM, registered, CrossOver       | the caller's     |
//! | [`end_session`]         | name is the per-game name, guard, directory exists        | DRM, registered, hint, CrossOver | the caller's     |
//! | [`end_session_with`]    | name is the per-game name, guard, directory exists        | the given runner dir, CrossOver  | the caller's     |
//!
//! The guard runs before any engine call, so a refused call touches nothing (T-96.1-06). `wineserver -k` is the
//! bottle's own: the engine op sets `WINEPREFIX` to the named bottle only, and nothing here names a second one.
//!
//! The registered engine reaches this module as data (`facts.registered_wineserver_bin`), not through a registry
//! read: the TypeScript launch wrote its engine selection only into its own mirror, the Rust registry is filled only
//! when `engine_bottle_prepare` succeeds, and a built-in engine launch that hit `dxvk-failed` keeps running, so a
//! Rust registry read would stop that game with CrossOver's wineserver. 96.2 moves the selection write into Rust and
//! then passes the registry's value to the same parameter.
//!
//! Stop's kill carries no bound of its own, as the TypeScript's spawned with none at all; the engine caps an
//! unbounded `wineserver -k` at 15 s (T-96.1-07), so a hung server can no longer hold the Stop button forever.
//!
//! Never panics and never returns an error: a kill or reap the engine refuses is a warn line inside the session end.
//! Secret hygiene (T-28-04): a log line names the mode, the bottle and the app id, never a path.

use std::path::Path;

use gamelib_core::process::BoxFuture;
use gamelib_core::shutdown::Registrant;
use gamelib_steaminstall::bridge_facts::{bottle_dir, bridge_bottle_name_for};
use serde_json::{json, Value};

use super::guard::{self, GuardRefusal};
use super::session_end::{kill_and_reap, wineserver_choice, SessionEnd};
use super::{BottleCtx, BottleFacts};
use crate::ports::BridgeEngine;
use crate::session::ports::QuitKill;

/// What Stop answered.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum StopAnswer {
    /// The bottle's wineserver was asked to end (whatever the kill answered).
    Stopped,
    /// The bottle's directory does not exist; nothing was stopped.
    Absent,
    /// The guard refused; the TypeScript guard's text, byte for byte.
    Refused(String),
}

impl StopAnswer {
    /// The wire answer: `{ status: "stopped" | "absent" }` or `{ status: "refused", error }`.
    pub fn to_json(&self) -> Value {
        match self {
            StopAnswer::Stopped => json!({ "status": "stopped" }),
            StopAnswer::Absent => json!({ "status": "absent" }),
            StopAnswer::Refused(error) => json!({ "status": "refused", "error": error }),
        }
    }
}

/// The per-game bottle name for `app_id`, or the guard's refusal.
fn guarded(ctx: &BottleCtx, app_id: &str, facts: &BottleFacts) -> Result<String, GuardRefusal> {
    guard::per_game_name(app_id, &facts.protected_names, &ctx.user_home)
}

/// Whether the bottle's directory exists under the Bottles root.
fn bottle_exists(ctx: &BottleCtx, name: &str) -> bool {
    bottle_dir(&ctx.user_home, name).exists()
}

/// A bin directory the caller named, `None` for an empty one (a falsy directory names nothing).
fn named(dir: Option<&str>) -> Option<&str> {
    dir.filter(|d| !d.is_empty())
}

/// The pre-checks the two end-of-session kills share, in the TypeScript's order: a bottle name that is exactly
/// this app's per-game name, the guard, and a directory on disk. `None` is the answer `false`, with no engine call.
fn session_bottle(
    ctx: &BottleCtx,
    app_id: &str,
    bottle_name: Option<&str>,
    facts: &BottleFacts,
) -> Option<String> {
    let given = bottle_name.filter(|n| !n.is_empty())?;
    if bridge_bottle_name_for(app_id).as_deref() != Some(given) {
        return None;
    }
    let name = guarded(ctx, app_id, facts).ok()?;
    bottle_exists(ctx, &name).then_some(name)
}

/// The session end the user's Stop runs for `bottle_name` (already through the guard): the DRM runner's wineserver, else
/// the registered engine's, else CrossOver's, no hint and no bound. One builder, so the Stop and the quit's launch-time
/// resolution ([`quit_kill_for`]) read the same facts the same way (D-964-07, Pitfall 6).
pub(crate) fn stop_session_end<'a>(
    app_id: &'a str,
    bottle_name: &'a str,
    facts: &'a BottleFacts,
) -> SessionEnd<'a> {
    SessionEnd {
        app_id,
        bottle_name,
        drm_runner_bin_dir: named(facts.drm_runner_bin_dir.as_deref()),
        registered_wineserver: named(facts.registered_wineserver_bin.as_deref()),
        engine_hint: None,
        hint_wine_bins: &facts.hint_wine_bins,
        timeout_ms: None,
    }
}

/// What a quit runs to end `app_id`'s per-game bottle (D-964-07): the wineserver and environment the user's Stop would
/// choose for these `facts` (the same guard, the same [`stop_session_end`], the same [`wineserver_choice`]) and the
/// bottle's directory under `user_home` as the `WINEPREFIX`. Called while the launch runs, on a plain OS thread, because
/// the choice can be an engine op (`engine_cx_resolve_bin_dir`) and the exit drain may make none. `None` when the guard
/// refuses the bottle or no wineserver can be named. A log line names the app id and never a path.
pub(crate) fn quit_kill_for(
    engine: &dyn BridgeEngine,
    user_home: &Path,
    app_id: &str,
    facts: &BottleFacts,
) -> Option<QuitKill> {
    let name = guard::per_game_name(app_id, &facts.protected_names, user_home).ok()?;
    let choice = wineserver_choice(engine, &stop_session_end(app_id, &name, facts))?;
    Some(QuitKill {
        wineserver: choice.bin,
        env: choice.env,
        prefix: bottle_dir(user_home, &name),
    })
}

/// Stops the app's own per-game bottle: `wineserver -k` (the DRM runner's, else the registered engine's, else a usable
/// hint's, else CrossOver's: `session_end::wineserver_choice`), then the reap. It stops; it never deletes.
pub fn stop(ctx: &BottleCtx, app_id: &str, facts: &BottleFacts) -> StopAnswer {
    let name = match guarded(ctx, app_id, facts) {
        Ok(name) => name,
        Err(refusal) => return StopAnswer::Refused(refusal.error_text()),
    };
    if !bottle_exists(ctx, &name) {
        log::info!("Steam {app_id}: stop: bottle {name:?} is absent, nothing to stop");
        return StopAnswer::Absent;
    }
    log::info!("Steam {app_id}: stop: wineserver -k for bottle {name:?}");
    // The answer is `Stopped` whatever the kill answered: the kill is best-effort, as it was in the TypeScript.
    kill_and_reap(ctx.engine.as_ref(), &stop_session_end(app_id, &name, facts));
    StopAnswer::Stopped
}

/// The deadline kill: ends the app's bottle with the wineserver of the engine actually running it, bounded by
/// `timeout_ms`. No existence check (the deadline fires with the game, the bottle is there). `true` only when a
/// `wineserver -k` ran to its end; a guard refusal answers `false` before any engine call.
pub fn kill(ctx: &BottleCtx, app_id: &str, facts: &BottleFacts, timeout_ms: u64) -> bool {
    let Ok(name) = guarded(ctx, app_id, facts) else {
        return false;
    };
    log::info!("Steam {app_id}: kill: wineserver -k for bottle {name:?}");
    kill_and_reap(
        ctx.engine.as_ref(),
        &SessionEnd {
            app_id,
            bottle_name: &name,
            drm_runner_bin_dir: named(facts.drm_runner_bin_dir.as_deref()),
            registered_wineserver: named(facts.registered_wineserver_bin.as_deref()),
            engine_hint: None,
            hint_wine_bins: &facts.hint_wine_bins,
            timeout_ms: Some(timeout_ms),
        },
    )
}

/// The end-of-session kill: like [`kill`], for a bottle the caller names and that must exist, with an optional
/// CrossOver wineserver hint. A hint that is relative or missing is one warn line (inside the session end) and the
/// choice falls back to CrossOver. `false`, with no engine call, for a missing or foreign name, a guard refusal or
/// a missing directory.
pub fn end_session(
    ctx: &BottleCtx,
    app_id: &str,
    bottle_name: Option<&str>,
    facts: &BottleFacts,
    timeout_ms: u64,
    engine_hint: Option<&str>,
) -> bool {
    let Some(name) = session_bottle(ctx, app_id, bottle_name, facts) else {
        return false;
    };
    log::info!("Steam {app_id}: end session: wineserver -k for bottle {name:?}");
    kill_and_reap(
        ctx.engine.as_ref(),
        &SessionEnd {
            app_id,
            bottle_name: &name,
            drm_runner_bin_dir: named(facts.drm_runner_bin_dir.as_deref()),
            registered_wineserver: named(facts.registered_wineserver_bin.as_deref()),
            engine_hint: named(engine_hint),
            hint_wine_bins: &facts.hint_wine_bins,
            timeout_ms: Some(timeout_ms),
        },
    )
}

/// The end-of-session kill with an explicit runner: the wineserver of `runner_bin_dir` (`CX_ROOT` its parent), or
/// CrossOver's when there is none. The registered runner may have changed since the game started (Phase 60 D-04),
/// so this never consults `facts.drm_runner_bin_dir` or `facts.registered_wineserver_bin`: a clone never joins a
/// stock wineserver or the reverse. Same pre-checks as [`end_session`].
pub fn end_session_with(
    ctx: &BottleCtx,
    app_id: &str,
    bottle_name: Option<&str>,
    facts: &BottleFacts,
    runner_bin_dir: Option<&str>,
    timeout_ms: u64,
) -> bool {
    let Some(name) = session_bottle(ctx, app_id, bottle_name, facts) else {
        return false;
    };
    log::info!("Steam {app_id}: end session with: wineserver -k for bottle {name:?}");
    kill_and_reap(
        ctx.engine.as_ref(),
        &SessionEnd {
            app_id,
            bottle_name: &name,
            drm_runner_bin_dir: named(runner_bin_dir),
            registered_wineserver: None,
            engine_hint: None,
            hint_wine_bins: &facts.hint_wine_bins,
            timeout_ms: Some(timeout_ms),
        },
    )
}

/// [`end_session_with`] for a caller on a tokio runtime: the launch head's overlay preparation, the DRM setup and the DRM
/// stage. This is the only way they end a session.
///
/// It runs on a plain OS thread of its own and **never** in `spawn_blocking`: a tokio blocking pool thread has the runtime
/// entered, and the shell's engine (`gamelib_engine::dispatch_sync`) answers `wrong-thread` there, so the resolve, the
/// `wineserver -k` and the reap would all be refused (96.1 CR-01, and again at the 97.3 gate, G1: the game is started with
/// `WINEMSYNC=1`, met the demo-status probe's non-msync wineserver that was never ended, and exited 1 on every Play).
///
/// Like `spawn_blocking`'s task, the thread is not cancelled when the future is dropped and ends by the engine's own
/// bounds. So a caller that exit must wait for passes its registrant as `held`: the thread keeps it for exactly the end,
/// whether or not anyone still waits, and lets it go before it answers (WR-03). A caller that passes `None` holds its own
/// for as long as it waits. `false` also when the thread could not start or was lost.
pub(crate) fn end_session_with_off_runtime(
    ctx: BottleCtx,
    app_id: String,
    bottle_name: Option<String>,
    facts: BottleFacts,
    runner_bin_dir: Option<String>,
    timeout_ms: u64,
    held: Option<Registrant>,
) -> BoxFuture<bool> {
    let (tx, rx) = tokio::sync::oneshot::channel();
    let id = app_id.clone();
    let spawned = std::thread::Builder::new()
        .name("steambridge-end-session".to_string())
        .spawn(move || {
            let killed = end_session_with(
                &ctx,
                &app_id,
                bottle_name.as_deref(),
                &facts,
                runner_bin_dir.as_deref(),
                timeout_ms,
            );
            // Released before the answer goes, so a caller that has its answer never still sees it registered.
            drop(held);
            // Nobody waits any more (a quit): the end has still run.
            let _ = tx.send(killed);
        });
    if spawned.is_err() {
        log::warn!("Steam {id}: the session end could not start a thread, no wineserver is ended");
    }
    // A thread that never started dropped its sender, so this answers `false`.
    Box::pin(async move { rx.await.unwrap_or(false) })
}

/// The engine the tests of the async session-end callers run over (the overlay's steps, the DRM setup's steps, the DRM
/// stage's port). A fake that answers on any thread cannot see the defect these callers had.
#[cfg(test)]
pub(crate) mod shell_rule {
    use std::sync::{mpsc, Arc, Mutex};
    use std::time::Duration;

    use serde_json::{json, Value};

    use crate::ports::BridgeEngine;

    /// Refuses as the shell's `ShellBridgeEngine` does (`gamelib_engine::dispatch_sync` answers `wrong-thread` wherever a
    /// tokio runtime is entered, a `spawn_blocking` pool thread included), and otherwise answers a CrossOver bin
    /// directory, a kill that ran and an empty reap. It keeps only the ops that got through.
    #[derive(Default)]
    pub(crate) struct ShellRuleEngine(Mutex<Vec<(String, Value)>>);

    impl ShellRuleEngine {
        /// The names of the ops that ran since the last call.
        pub(crate) fn take(&self) -> Vec<(String, Value)> {
            std::mem::take(&mut *self.0.lock().unwrap_or_else(|e| e.into_inner()))
        }
    }

    /// The op names of `ran`, in order.
    pub(crate) fn names(ran: &[(String, Value)]) -> Vec<&str> {
        ran.iter().map(|(op, _)| op.as_str()).collect()
    }

    impl BridgeEngine for ShellRuleEngine {
        fn op(&self, op: &str, args: Value) -> Result<Value, String> {
            if tokio::runtime::Handle::try_current().is_ok() {
                return Err(format!("{op}:wrong-thread"));
            }
            self.0
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .push((op.to_string(), args));
            Ok(match op {
                "engine_cx_resolve_bin_dir" => json!("/cx/bin"),
                "engine_bottle_kill_wineserver" => json!(true),
                _ => Value::Null,
            })
        }
    }

    /// [`ShellRuleEngine`]'s rule, with a `wineserver -k` that stays inside the engine until the test releases it.
    pub(crate) struct HeldKill {
        rule: ShellRuleEngine,
        inside: mpsc::Sender<()>,
        release: Mutex<mpsc::Receiver<()>>,
    }

    /// The test's end of a [`HeldKill`].
    pub(crate) struct Hold {
        /// Hears the kill arrive inside the engine.
        pub(crate) inside: mpsc::Receiver<()>,
        /// Lets the kill return.
        pub(crate) release: mpsc::Sender<()>,
    }

    impl HeldKill {
        pub(crate) fn new() -> (Arc<HeldKill>, Hold) {
            let (inside, on_inside) = mpsc::channel();
            let (release, released) = mpsc::channel();
            let engine = HeldKill {
                rule: ShellRuleEngine::default(),
                inside,
                release: Mutex::new(released),
            };
            let hold = Hold {
                inside: on_inside,
                release,
            };
            (Arc::new(engine), hold)
        }
    }

    impl BridgeEngine for HeldKill {
        fn op(&self, op: &str, args: Value) -> Result<Value, String> {
            let answer = self.rule.op(op, args)?;
            if op == "engine_bottle_kill_wineserver" {
                let _ = self.inside.send(());
                // The bound only keeps a broken build from hanging; a passing test releases it first.
                let _ = self
                    .release
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .recv_timeout(Duration::from_secs(5));
            }
            Ok(answer)
        }
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;
    use std::sync::{Arc, Mutex};

    use gamelib_core::shutdown::Shutdown;

    use super::*;
    use crate::ports::BridgeEngine;

    /// Records every `(op, args)`; answers a CrossOver bin dir, a successful kill and an empty reap.
    struct Rec(Mutex<Vec<(String, Value)>>);

    impl Rec {
        fn ops(&self) -> Vec<String> {
            self.0
                .lock()
                .unwrap()
                .iter()
                .map(|(o, _)| o.clone())
                .collect()
        }
        fn args(&self, op: &str) -> Vec<Value> {
            self.0
                .lock()
                .unwrap()
                .iter()
                .filter(|(o, _)| o == op)
                .map(|(_, a)| a.clone())
                .collect()
        }
    }

    impl BridgeEngine for Rec {
        fn op(&self, op: &str, args: Value) -> Result<Value, String> {
            self.0.lock().unwrap().push((op.to_string(), args));
            match op {
                "engine_cx_resolve_bin_dir" => Ok(json!("/cx/bin")),
                "engine_bottle_kill_wineserver" => Ok(json!(true)),
                _ => Ok(json!(null)),
            }
        }
    }

    fn setup(bottles: &[&str]) -> (tempfile::TempDir, BottleCtx, Arc<Rec>) {
        let dir = tempfile::tempdir().unwrap();
        for b in bottles {
            std::fs::create_dir_all(bottle_dir(dir.path(), b)).unwrap();
        }
        let rec = Arc::new(Rec(Mutex::new(Vec::new())));
        let ctx = BottleCtx::new(rec.clone(), PathBuf::from(dir.path()), Shutdown::new());
        (dir, ctx, rec)
    }

    const OWN: &str = "GameLibSteamBridge-206060";

    #[test]
    fn stop_answers_stopped_and_names_only_its_own_bottle() {
        let (_h, ctx, rec) = setup(&[OWN, "GameLibSteamBridge-2060"]);
        let a = stop(&ctx, "206060", &BottleFacts::default());
        assert_eq!(a, StopAnswer::Stopped);
        assert_eq!(a.to_json(), json!({ "status": "stopped" }));
        assert_eq!(
            rec.ops(),
            [
                "engine_cx_resolve_bin_dir",
                "engine_bottle_kill_wineserver",
                "engine_bottle_reap_survivors"
            ]
        );
        for op in [
            "engine_bottle_kill_wineserver",
            "engine_bottle_reap_survivors",
        ] {
            assert_eq!(rec.args(op)[0]["bottleName"], json!(OWN));
        }
        // Stop passes no bound: the engine caps the kill.
        assert!(rec.args("engine_bottle_kill_wineserver")[0]
            .get("timeoutMs")
            .is_none());
    }

    #[test]
    fn stop_refuses_before_any_engine_call() {
        let (_h, ctx, rec) = setup(&[OWN]);
        let protected = BottleFacts {
            protected_names: vec![format!(" {OWN} ")],
            ..BottleFacts::default()
        };
        let a = stop(&ctx, "206060", &protected);
        assert_eq!(
            a.to_json(),
            json!({ "status": "refused",
                "error": format!("Refusing to remove protected bottle \"{OWN}\".") })
        );
        assert_eq!(
            stop(&ctx, "abc", &BottleFacts::default()).to_json(),
            json!({ "status": "refused", "error": "Invalid appId: \"abc\"" })
        );
        assert!(rec.ops().is_empty());
    }

    #[test]
    fn stop_of_an_absent_bottle_makes_no_engine_call() {
        let (_h, ctx, rec) = setup(&["GameLibSteamBridge-1"]);
        assert_eq!(
            stop(&ctx, "206060", &BottleFacts::default()).to_json(),
            json!({ "status": "absent" })
        );
        assert!(rec.ops().is_empty());
    }

    #[test]
    fn kill_has_no_existence_check_and_passes_its_bound() {
        let (_h, ctx, rec) = setup(&[]);
        let facts = BottleFacts {
            registered_wineserver_bin: Some("/eng/wineserver".to_string()),
            ..BottleFacts::default()
        };
        assert!(kill(&ctx, "206060", &facts, 15_000));
        assert_eq!(
            rec.args("engine_bottle_kill_wineserver")[0]["timeoutMs"],
            json!(15_000)
        );
    }

    #[test]
    fn kill_of_a_refused_bottle_answers_false_with_no_call() {
        let (_h, ctx, rec) = setup(&[OWN]);
        assert!(!kill(&ctx, "x1", &BottleFacts::default(), 10_000));
        assert!(!kill(&ctx, "GameLibSteam", &BottleFacts::default(), 10_000));
        assert!(rec.ops().is_empty());
    }

    #[test]
    fn end_session_checks_the_name_the_guard_and_the_directory() {
        let (_h, ctx, rec) = setup(&[OWN]);
        let f = BottleFacts::default();
        assert!(!end_session(&ctx, "206060", None, &f, 10_000, None));
        assert!(!end_session(&ctx, "206060", Some(""), &f, 10_000, None));
        assert!(!end_session(
            &ctx,
            "206060",
            Some("GameLibSteamBridge-1284190"),
            &f,
            10_000,
            None
        ));
        assert!(!end_session(
            &ctx,
            "1284190",
            Some("GameLibSteamBridge-1284190"),
            &f,
            10_000,
            None
        ));
        assert!(rec.ops().is_empty());
        assert!(end_session(&ctx, "206060", Some(OWN), &f, 10_000, None));
        assert_eq!(rec.args("engine_bottle_reap_survivors").len(), 1);
    }

    #[test]
    fn end_session_with_ignores_the_drm_runner_and_the_registered_engine() {
        let (_h, ctx, rec) = setup(&[OWN]);
        let facts = BottleFacts {
            drm_runner_bin_dir: Some("/drm/bin".to_string()),
            registered_wineserver_bin: Some("/eng/wineserver".to_string()),
            ..BottleFacts::default()
        };
        assert!(end_session_with(
            &ctx,
            "206060",
            Some(OWN),
            &facts,
            Some("/prev/bin"),
            10_000
        ));
        let kill = &rec.args("engine_bottle_kill_wineserver")[0];
        assert_eq!(kill["wineserverBin"], json!("/prev/bin/wineserver"));
        assert_eq!(kill["extraEnv"], json!({ "CX_ROOT": "/prev" }));

        assert!(end_session_with(
            &ctx,
            "206060",
            Some(OWN),
            &facts,
            None,
            10_000
        ));
        let kill = &rec.args("engine_bottle_kill_wineserver")[1];
        assert_eq!(kill["wineserverBin"], json!("/cx/bin/wineserver"));
    }

    #[test]
    fn facts_decode_from_the_recorded_shape_and_reject_a_stray_member() {
        let ok: BottleFacts = serde_json::from_value(json!({
            "protectedNames": ["a"],
            "drmRunnerBinDir": null,
            "registeredWineserverBin": "/e/wineserver",
            "hintWineBins": ["/w"]
        }))
        .unwrap();
        assert_eq!(ok.protected_names, ["a"]);
        assert!(ok.drm_runner_bin_dir.is_none());
        assert!(serde_json::from_value::<BottleFacts>(json!({ "protected": [] })).is_err());
    }

    /// An engine that answers every op with an error: a CrossOver that cannot be found.
    struct Mute;

    impl BridgeEngine for Mute {
        fn op(&self, op: &str, _args: Value) -> Result<Value, String> {
            Err(format!("no answer to {op}"))
        }
    }

    fn env_of(kill: &QuitKill) -> Vec<(String, String)> {
        let mut env = kill.env.clone();
        env.sort();
        env
    }

    #[test]
    fn the_quit_kill_takes_the_drm_runner_wineserver() {
        let (home, _ctx, rec) = setup(&[]);
        let facts = BottleFacts {
            drm_runner_bin_dir: Some("/x/drm/bin".to_string()),
            ..BottleFacts::default()
        };
        let kill = quit_kill_for(rec.as_ref(), home.path(), "206060", &facts).expect("a kill");
        assert_eq!(kill.wineserver, "/x/drm/bin/wineserver");
        assert_eq!(
            env_of(&kill),
            [("CX_ROOT".to_string(), "/x/drm".to_string())]
        );
        assert_eq!(kill.prefix, bottle_dir(home.path(), OWN));
        assert!(rec.ops().is_empty(), "the DRM arm asks the engine nothing");
    }

    #[test]
    fn the_quit_kill_takes_the_registered_wineserver_as_the_crossover_user() {
        let (home, _ctx, rec) = setup(&[]);
        let facts = BottleFacts {
            registered_wineserver_bin: Some("/e/bin/wineserver".to_string()),
            ..BottleFacts::default()
        };
        let kill = quit_kill_for(rec.as_ref(), home.path(), "206060", &facts).expect("a kill");
        assert_eq!(kill.wineserver, "/e/bin/wineserver");
        assert_eq!(
            env_of(&kill),
            [("USER".to_string(), "crossover".to_string())]
        );
        assert_eq!(kill.prefix, bottle_dir(home.path(), OWN));
        assert!(rec.ops().is_empty());
    }

    #[test]
    fn the_quit_kill_falls_back_to_crossover_and_to_none() {
        let (home, _ctx, rec) = setup(&[]);
        let hints = BottleFacts {
            hint_wine_bins: vec!["/cx/hint/bin/wine".to_string()],
            ..BottleFacts::default()
        };
        let kill = quit_kill_for(rec.as_ref(), home.path(), "206060", &hints).expect("a kill");
        assert_eq!(kill.wineserver, "/cx/bin/wineserver");
        assert_eq!(env_of(&kill), [("CX_ROOT".to_string(), "/cx".to_string())]);
        assert_eq!(rec.ops(), ["engine_cx_resolve_bin_dir"]);
        assert_eq!(
            rec.args("engine_cx_resolve_bin_dir")[0],
            json!({ "hintWineBins": ["/cx/hint/bin/wine"] })
        );

        assert!(
            quit_kill_for(&Mute, home.path(), "206060", &BottleFacts::default()).is_none(),
            "an engine that finds no CrossOver records no quit kill"
        );
    }

    #[test]
    fn a_guarded_bottle_gets_no_quit_kill() {
        let (home, _ctx, rec) = setup(&[]);
        let protected = BottleFacts {
            protected_names: vec![format!(" {OWN} ")],
            registered_wineserver_bin: Some("/e/bin/wineserver".to_string()),
            ..BottleFacts::default()
        };
        assert!(quit_kill_for(rec.as_ref(), home.path(), "206060", &protected).is_none());
        assert!(
            quit_kill_for(
                rec.as_ref(),
                home.path(),
                "not-an-app-id",
                &BottleFacts::default()
            )
            .is_none(),
            "a non-numeric appId has no per-game bottle"
        );
        assert!(rec.ops().is_empty(), "a refusal asks the engine nothing");
    }

    #[test]
    fn the_stop_and_the_quit_choose_the_same_wineserver() {
        let cases = [
            BottleFacts::default(),
            BottleFacts {
                drm_runner_bin_dir: Some("/x/drm/bin".to_string()),
                registered_wineserver_bin: Some("/e/bin/wineserver".to_string()),
                ..BottleFacts::default()
            },
            BottleFacts {
                registered_wineserver_bin: Some("/e/bin/wineserver".to_string()),
                ..BottleFacts::default()
            },
            BottleFacts {
                hint_wine_bins: vec!["/cx/hint/bin/wine".to_string()],
                ..BottleFacts::default()
            },
        ];
        for facts in cases {
            let (home, ctx, rec) = setup(&[OWN]);
            assert_eq!(stop(&ctx, "206060", &facts), StopAnswer::Stopped);
            let kill = quit_kill_for(rec.as_ref(), home.path(), "206060", &facts).expect("a kill");
            let stop_kill = &rec.args("engine_bottle_kill_wineserver")[0];
            assert_eq!(stop_kill["wineserverBin"], json!(kill.wineserver));
            let stop_env: Vec<(String, String)> = {
                let mut env: Vec<(String, String)> = stop_kill["extraEnv"]
                    .as_object()
                    .unwrap()
                    .iter()
                    .map(|(k, v)| (k.clone(), v.as_str().unwrap().to_string()))
                    .collect();
                env.sort();
                env
            };
            assert_eq!(stop_env, env_of(&kill));
        }
    }
}
