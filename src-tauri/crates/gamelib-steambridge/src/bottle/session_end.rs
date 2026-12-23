//! The one session end (96.1-02, OD-1): `wineserver -k` a per-game bottle, then reap what it left.
//!
//! `endPerGameBridgeBottleSession` (the redist runner's) and the Stop button's `killForRegisteredEngine` are the
//! same act: pick the bottle's wineserver, kill it through `engine_bottle_kill_wineserver`, then reap every survivor
//! of the prefix through `engine_bottle_reap_survivors` (scope `all`). They shared the engine's primitives in the
//! TypeScript and must share one Rust function, or the wineserver choice drifts between the two (Pitfall 6).
//!
//! The wineserver is, in order:
//! 1. a DRM runner's own bin directory (`<dir>/wineserver`, `CX_ROOT` its parent), with the caller's timeout;
//! 2. the registered non-CrossOver engine's wineserver (`USER=crossover`), the caller's timeout or 10 s;
//! 3. a usable engine hint, absolute and existing (`USER=crossover`), the caller's timeout or 10 s; an unusable one
//!    is one warn line and the choice moves on;
//! 4. CrossOver's own, through `engine_cx_resolve_bin_dir { hintWineBins }` (`CX_ROOT`), the caller's timeout.
//!
//! An arm without a timeout leaves `timeoutMs` out of the kill's arguments, and the engine applies its own cap
//! (`KILL_TIMEOUT_MS`, 15 s). The reap always follows, also when no wineserver could be named, because `-k` reaches
//! the bottle's own server only.
//!
//! Every effect is a [`BridgeEngine::op`] string op over the engine's existing primitives: nothing here spawns,
//! signals or deletes (the SC2 source rule in `meta/__tests__/rustSourceRules.test.ts` holds that).
//!
//! Secret hygiene (T-28-04, T-96.1-05): a log line carries the app id and a reason word, never a path.

use std::path::Path;

use serde_json::{json, Map, Value};

use crate::ports::BridgeEngine;

/// The kill's timeout on the registered and hint arms when the caller gives none (the TS `timeoutMs ?? 10000`).
pub const REGISTERED_KILL_DEFAULT_MS: u64 = 10_000;

/// What one session end is asked to do. Every wineserver input is data (D-06); nothing is read from the bottle.
#[derive(Clone, Copy)]
pub struct SessionEnd<'a> {
    /// The app id, for log lines only.
    pub app_id: &'a str,
    /// The per-game bottle whose session ends. The caller has already put it through the guard.
    pub bottle_name: &'a str,
    /// A DRM runner's wineserver bin directory.
    pub drm_runner_bin_dir: Option<&'a str>,
    /// The registered non-CrossOver engine's wineserver.
    pub registered_wineserver: Option<&'a str>,
    /// The caller's engine hint: used only when absolute and existing (T-96.1-04).
    pub engine_hint: Option<&'a str>,
    /// The wine binaries that hint where a CrossOver install is (`hintWineBins`).
    pub hint_wine_bins: &'a [String],
    /// The kill's bound. `None` takes the arm's own default.
    pub timeout_ms: Option<u64>,
}

/// A directory's parent as text (`CX_ROOT` is the bin directory's parent).
fn parent_text(dir: &str) -> String {
    Path::new(dir)
        .parent()
        .map_or_else(|| "/".to_string(), |p| p.to_string_lossy().into_owned())
}

/// `<dir>/wineserver`, with `CX_ROOT` set to the directory's parent.
fn under_cx_root(dir: &str) -> (String, Map<String, Value>) {
    let mut env = Map::new();
    env.insert("CX_ROOT".to_string(), json!(parent_text(dir)));
    (format!("{}/wineserver", dir.trim_end_matches('/')), env)
}

/// A built-in engine's own wineserver, run as the CrossOver user.
fn as_crossover_user(bin: &str) -> (String, Map<String, Value>) {
    let mut env = Map::new();
    env.insert("USER".to_string(), json!("crossover"));
    (bin.to_string(), env)
}

/// The wineserver a session end kills with: its binary, the environment it runs with and the timeout the arm passes
/// (`None`: the engine's cap).
pub(crate) struct WineserverChoice {
    pub(crate) bin: String,
    pub(crate) env: Vec<(String, String)>,
    pub(crate) timeout_ms: Option<u64>,
}

impl WineserverChoice {
    fn new(bin: String, env: Map<String, Value>, timeout_ms: Option<u64>) -> WineserverChoice {
        // Every value the arms put in the environment is text.
        let env = env
            .into_iter()
            .filter_map(|(key, value)| value.as_str().map(|text| (key, text.to_string())))
            .collect();
        WineserverChoice {
            bin,
            env,
            timeout_ms,
        }
    }
}

/// The one chooser of the wineserver a per-game bottle's session end uses (OD-1, Pitfall 6): [`kill_and_reap`] runs it, and
/// so does the quit's launch-time resolution ([`crate::bottle::stop::quit_kill_for`], D-964-07), so the quit's
/// `wineserver -k` is exactly the one the user's Stop would run. `None`, with one warn line, when no wineserver can be
/// named. The arms are the module docs' list, in order.
pub(crate) fn wineserver_choice(
    engine: &dyn BridgeEngine,
    req: &SessionEnd,
) -> Option<WineserverChoice> {
    let app_id = req.app_id;
    if let Some(dir) = req.drm_runner_bin_dir {
        let (bin, env) = under_cx_root(dir);
        return Some(WineserverChoice::new(bin, env, req.timeout_ms));
    }
    let engine_timeout = Some(req.timeout_ms.unwrap_or(REGISTERED_KILL_DEFAULT_MS));
    if let Some(bin) = req.registered_wineserver {
        let (bin, env) = as_crossover_user(bin);
        return Some(WineserverChoice::new(bin, env, engine_timeout));
    }
    if let Some(bin) = req.engine_hint {
        if Path::new(bin).is_absolute() && Path::new(bin).exists() {
            let (bin, env) = as_crossover_user(bin);
            return Some(WineserverChoice::new(bin, env, engine_timeout));
        }
        log::warn!(
            "Steam {app_id}: ignoring an unusable engine wineserver hint at the session end"
        );
    }
    match engine.op(
        "engine_cx_resolve_bin_dir",
        json!({ "hintWineBins": req.hint_wine_bins }),
    ) {
        Ok(Value::String(dir)) if !dir.is_empty() => {
            let (bin, env) = under_cx_root(&dir);
            Some(WineserverChoice::new(bin, env, req.timeout_ms))
        }
        Ok(_) => {
            log::warn!("Steam {app_id}: no CrossOver install found, skipping wineserver -k");
            None
        }
        // A lookup that did not run says nothing about whether CrossOver is installed.
        Err(error) => {
            log::warn!(
                "Steam {app_id}: the CrossOver lookup failed ({}), skipping wineserver -k",
                error_word(&error)
            );
            None
        }
    }
}

/// An engine error as a log line may carry it: the engine's fixed word (`engine_cx_resolve_bin_dir:wrong-thread`), and a
/// stand-in for anything that is not shaped like one, so no path reaches the log (T-28-04).
fn error_word(error: &str) -> &str {
    let plain = (1..=96).contains(&error.len())
        && error
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-' | b':'));
    if plain {
        error
    } else {
        "engine-error"
    }
}

/// Ends the bottle's wineserver session and reaps its survivors. `true` only when a `wineserver -k` ran to its
/// end. Never panics; a kill or reap the engine refuses is a warn line and the reap still runs.
pub fn kill_and_reap(engine: &dyn BridgeEngine, req: &SessionEnd) -> bool {
    let app_id = req.app_id;
    let killed = match wineserver_choice(engine, req) {
        Some(choice) => {
            let env: Map<String, Value> = choice
                .env
                .into_iter()
                .map(|(key, value)| (key, json!(value)))
                .collect();
            let mut args = json!({
                "bottleName": req.bottle_name,
                "wineserverBin": choice.bin,
                "extraEnv": env,
            });
            if let (Some(ms), Some(map)) = (choice.timeout_ms, args.as_object_mut()) {
                map.insert("timeoutMs".to_string(), json!(ms));
            }
            match engine.op("engine_bottle_kill_wineserver", args) {
                Ok(answer) => answer == Value::Bool(true),
                Err(error) => {
                    log::warn!(
                        "Steam {app_id}: wineserver -k failed ({})",
                        error_word(&error)
                    );
                    false
                }
            }
        }
        None => false,
    };
    // `-k` reaches the bottle's server only: end what a dead server left behind.
    if let Err(error) = engine.op(
        "engine_bottle_reap_survivors",
        json!({ "bottleName": req.bottle_name, "scope": "all" }),
    ) {
        log::warn!(
            "Steam {app_id}: could not reap the bottle's leftover processes ({})",
            error_word(&error)
        );
    }
    killed
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;

    use super::*;

    /// Records every `(op, args)` and answers from a script keyed by op.
    struct Fake {
        calls: Mutex<Vec<(String, Value)>>,
        resolve: Result<Value, String>,
        kill: Result<Value, String>,
        reap: Result<Value, String>,
    }

    impl Fake {
        fn new() -> Self {
            Fake {
                calls: Mutex::new(Vec::new()),
                resolve: Ok(json!("/cx/bin")),
                kill: Ok(json!(true)),
                reap: Ok(json!(null)),
            }
        }
        fn calls(&self) -> Vec<(String, Value)> {
            self.calls.lock().unwrap().clone()
        }
        fn names(&self) -> Vec<String> {
            self.calls().into_iter().map(|(op, _)| op).collect()
        }
    }

    impl BridgeEngine for Fake {
        fn op(&self, op: &str, args: Value) -> Result<Value, String> {
            self.calls.lock().unwrap().push((op.to_string(), args));
            match op {
                "engine_cx_resolve_bin_dir" => self.resolve.clone(),
                "engine_bottle_kill_wineserver" => self.kill.clone(),
                "engine_bottle_reap_survivors" => self.reap.clone(),
                other => Err(format!("unexpected op {other}")),
            }
        }
    }

    fn req<'a>() -> SessionEnd<'a> {
        SessionEnd {
            app_id: "206060",
            bottle_name: "GameLibSteamBridge-206060",
            drm_runner_bin_dir: None,
            registered_wineserver: None,
            engine_hint: None,
            hint_wine_bins: &[],
            timeout_ms: None,
        }
    }

    #[test]
    fn drm_dir_kills_with_cx_root_then_reaps_without_a_resolve() {
        let engine = Fake::new();
        let ok = kill_and_reap(
            &engine,
            &SessionEnd {
                drm_runner_bin_dir: Some("/x/drm/bin"),
                ..req()
            },
        );
        assert!(ok);
        let calls = engine.calls();
        assert_eq!(
            engine.names(),
            [
                "engine_bottle_kill_wineserver",
                "engine_bottle_reap_survivors"
            ]
        );
        assert_eq!(
            calls[0].1,
            json!({
                "bottleName": "GameLibSteamBridge-206060",
                "wineserverBin": "/x/drm/bin/wineserver",
                "extraEnv": { "CX_ROOT": "/x/drm" },
            })
        );
        assert_eq!(
            calls[1].1,
            json!({ "bottleName": "GameLibSteamBridge-206060", "scope": "all" })
        );
    }

    #[test]
    fn drm_dir_passes_the_callers_timeout_and_trims_a_trailing_slash() {
        let engine = Fake::new();
        kill_and_reap(
            &engine,
            &SessionEnd {
                drm_runner_bin_dir: Some("/x/drm/bin/"),
                timeout_ms: Some(20_000),
                ..req()
            },
        );
        let kill = &engine.calls()[0].1;
        assert_eq!(kill["wineserverBin"], json!("/x/drm/bin/wineserver"));
        assert_eq!(kill["timeoutMs"], json!(20_000));
    }

    #[test]
    fn registered_wineserver_runs_as_crossover_user_with_ten_seconds_by_default() {
        let engine = Fake::new();
        let ok = kill_and_reap(
            &engine,
            &SessionEnd {
                registered_wineserver: Some("/e/bin/wineserver"),
                ..req()
            },
        );
        assert!(ok);
        let calls = engine.calls();
        assert_eq!(
            engine.names(),
            [
                "engine_bottle_kill_wineserver",
                "engine_bottle_reap_survivors"
            ]
        );
        assert_eq!(
            calls[0].1,
            json!({
                "bottleName": "GameLibSteamBridge-206060",
                "wineserverBin": "/e/bin/wineserver",
                "extraEnv": { "USER": "crossover" },
                "timeoutMs": 10_000,
            })
        );
    }

    #[test]
    fn registered_wineserver_takes_the_given_timeout_over_the_default() {
        let engine = Fake::new();
        kill_and_reap(
            &engine,
            &SessionEnd {
                registered_wineserver: Some("/e/bin/wineserver"),
                timeout_ms: Some(20_000),
                ..req()
            },
        );
        assert_eq!(engine.calls()[0].1["timeoutMs"], json!(20_000));
    }

    #[test]
    fn registered_wineserver_wins_over_a_hint_and_the_drm_dir_wins_over_both() {
        let engine = Fake::new();
        kill_and_reap(
            &engine,
            &SessionEnd {
                drm_runner_bin_dir: Some("/x/drm/bin"),
                registered_wineserver: Some("/e/bin/wineserver"),
                engine_hint: Some("/h/bin/wineserver"),
                ..req()
            },
        );
        assert_eq!(
            engine.calls()[0].1["wineserverBin"],
            json!("/x/drm/bin/wineserver")
        );
        let engine = Fake::new();
        kill_and_reap(
            &engine,
            &SessionEnd {
                registered_wineserver: Some("/e/bin/wineserver"),
                engine_hint: Some("/h/bin/wineserver"),
                ..req()
            },
        );
        assert_eq!(
            engine.calls()[0].1["wineserverBin"],
            json!("/e/bin/wineserver")
        );
    }

    #[test]
    fn a_usable_hint_is_used_with_the_default_timeout_and_no_resolve() {
        let engine = Fake::new();
        let exe = std::env::current_exe().unwrap();
        let hint = exe.to_string_lossy().into_owned();
        let ok = kill_and_reap(
            &engine,
            &SessionEnd {
                engine_hint: Some(&hint),
                ..req()
            },
        );
        assert!(ok);
        let calls = engine.calls();
        assert_eq!(
            engine.names(),
            [
                "engine_bottle_kill_wineserver",
                "engine_bottle_reap_survivors"
            ]
        );
        assert_eq!(calls[0].1["wineserverBin"], json!(hint));
        assert_eq!(calls[0].1["extraEnv"], json!({ "USER": "crossover" }));
        assert_eq!(calls[0].1["timeoutMs"], json!(10_000));
    }

    #[test]
    fn a_relative_or_missing_hint_falls_through_to_the_crossover_resolve() {
        for hint in ["relative/wineserver", "/definitely/not/here/wineserver"] {
            let engine = Fake::new();
            let hints = vec!["/cx/hint/bin/wine".to_string()];
            let ok = kill_and_reap(
                &engine,
                &SessionEnd {
                    engine_hint: Some(hint),
                    hint_wine_bins: &hints,
                    ..req()
                },
            );
            assert!(ok, "{hint}");
            let calls = engine.calls();
            assert_eq!(
                engine.names(),
                [
                    "engine_cx_resolve_bin_dir",
                    "engine_bottle_kill_wineserver",
                    "engine_bottle_reap_survivors"
                ],
                "{hint}"
            );
            assert_eq!(calls[0].1, json!({ "hintWineBins": ["/cx/hint/bin/wine"] }));
            assert_eq!(
                calls[1].1,
                json!({
                    "bottleName": "GameLibSteamBridge-206060",
                    "wineserverBin": "/cx/bin/wineserver",
                    "extraEnv": { "CX_ROOT": "/cx" },
                })
            );
        }
    }

    #[test]
    fn the_crossover_arm_passes_the_callers_timeout_only_when_given() {
        let engine = Fake::new();
        kill_and_reap(
            &engine,
            &SessionEnd {
                timeout_ms: Some(20_000),
                ..req()
            },
        );
        assert_eq!(engine.calls()[1].1["timeoutMs"], json!(20_000));
    }

    #[test]
    fn a_resolve_that_answers_empty_or_errors_kills_nothing_but_still_reaps() {
        for resolve in [Ok(json!("")), Err("boom".to_string()), Ok(json!(null))] {
            let mut engine = Fake::new();
            engine.resolve = resolve;
            let ok = kill_and_reap(&engine, &req());
            assert!(!ok);
            assert_eq!(
                engine.names(),
                ["engine_cx_resolve_bin_dir", "engine_bottle_reap_survivors"]
            );
        }
    }

    #[test]
    fn a_kill_that_answers_false_or_errors_is_false_and_the_reap_still_runs() {
        for kill in [
            Ok(json!(false)),
            Err("timeout".to_string()),
            Ok(json!("yes")),
        ] {
            let mut engine = Fake::new();
            engine.kill = kill;
            let ok = kill_and_reap(
                &engine,
                &SessionEnd {
                    registered_wineserver: Some("/e/bin/wineserver"),
                    ..req()
                },
            );
            assert!(!ok);
            assert_eq!(
                engine.names(),
                [
                    "engine_bottle_kill_wineserver",
                    "engine_bottle_reap_survivors"
                ]
            );
        }
    }

    #[test]
    fn a_log_line_carries_an_engine_word_and_never_a_path() {
        for word in [
            "engine_cx_resolve_bin_dir:wrong-thread",
            "engine_bottle_reap_survivors:wrong-thread",
            "reap-refused",
        ] {
            assert_eq!(error_word(word), word);
        }
        for text in [
            "",
            "/Users/someone/Library/Application Support/CrossOver",
            "C:\\windows\\system32",
            "spawn failed: no such file",
            "engine_op:no-runtime (os error 35)",
        ] {
            assert_eq!(error_word(text), "engine-error", "{text:?}");
        }
    }

    #[test]
    fn a_reap_error_does_not_change_the_answer() {
        let mut engine = Fake::new();
        engine.reap = Err("bad-args".to_string());
        assert!(kill_and_reap(
            &engine,
            &SessionEnd {
                registered_wineserver: Some("/e/bin/wineserver"),
                ..req()
            },
        ));
    }
}
