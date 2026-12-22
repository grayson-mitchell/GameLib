//! Ending a game's wine server, the TypeScript `shutdownWine` (98.3-09): the CrossOver bottle's own wineserver, else
//! the wineserver of the wine in use, else `wineboot -k`. One copy for every store whose Stop ends wine.
//!
//! [`shutdown_wine`] starts no process. Each store crate reaches the three commands through its own launch steps, so a
//! test can script them. [`spawn_wineserver_kill`] and [`kill_crossover_bottle_wineserver`] are what GOG's and Epic's
//! production steps run: `gamelib-proc` helpers under the time limit.

use std::collections::BTreeMap;
use std::future::Future;
use std::path::Path;
use std::pin::Pin;
use std::sync::Arc;
use std::time::Duration;

use serde_json::Value;

use crate::ctx::LaunchCtx;
use crate::runner::spawn_async::{spawn_async, SpawnAsyncArgs};
use crate::runner::stream::NullSink;

/// The time `wineserver -k` is given, by the spawn and by the bottle's kill alike.
pub const WINESERVER_KILL_TIMEOUT_MS: u64 = 15_000;

/// A future one shutdown command answers.
pub type ShutdownFuture<'a, T> = Pin<Box<dyn Future<Output = T> + Send + 'a>>;

/// The commands a shutdown runs, and the line it writes when one did not finish.
pub trait WineShutdownSteps: Send + Sync {
    /// Ends the wineserver of a CrossOver bottle. `false` when the kill did not run to an exit.
    fn kill_bottle_wineserver<'a>(
        &'a self,
        bottle: &'a str,
        wineserver: &'a str,
    ) -> ShutdownFuture<'a, bool>;

    /// `wineserver -k` over the prefix, within [`WINESERVER_KILL_TIMEOUT_MS`]. `true` when the limit ended it. A
    /// command that could not be started answers `false`: there is nothing more to do for it.
    fn spawn_wineserver<'a>(
        &'a self,
        wineserver: &'a str,
        wine_prefix: &'a str,
    ) -> ShutdownFuture<'a, bool>;

    /// A wine command of the game's settings, waited for. Its result is not read.
    fn run_wine_helper<'a>(
        &'a self,
        settings: &'a Value,
        command_parts: Vec<String>,
        proton_verb: &'static str,
    ) -> ShutdownFuture<'a, ()>;

    /// A warning in `gamelib.log`: fixed words, no path and no bottle name.
    fn warn(&self, message: &str);
}

/// `wineserver -k` over `wine_prefix`, within [`WINESERVER_KILL_TIMEOUT_MS`]. `true` when the limit ended it. A command
/// that could not be started answers `false`.
pub async fn spawn_wineserver_kill(ctx: &LaunchCtx, wineserver: &str, wine_prefix: &str) -> bool {
    let mut env = BTreeMap::new();
    env.insert("WINEPREFIX".to_string(), wine_prefix.to_string());
    let call = SpawnAsyncArgs {
        stream_id: String::new(),
        command: wineserver.to_string(),
        args: vec!["-k".to_string()],
        cwd: None,
        env: Some(env),
        timeout_ms: Some(WINESERVER_KILL_TIMEOUT_MS as f64),
        windows_hide: false,
        observe: false,
    };
    spawn_async(ctx, call, Arc::new(NullSink))
        .await
        .is_ok_and(|result| result.timed_out)
}

/// Ends the wineserver of a CrossOver bottle, with the engine's guarded kill. The CrossOver root is two levels above the
/// wineserver. `false` when the kill did not run to an exit.
pub async fn kill_crossover_bottle_wineserver(
    ctx: &LaunchCtx,
    bottle: &str,
    wineserver: &str,
) -> bool {
    let env = vec![
        ("CX_ROOT".to_string(), dirname(&dirname(wineserver))),
        ("CX_BOTTLE".to_string(), bottle.to_string()),
    ];
    gamelib_engine::bottles::lifecycle::kill_bottle_wineserver(
        &ctx.engine,
        bottle,
        wineserver,
        &env,
        Duration::from_millis(WINESERVER_KILL_TIMEOUT_MS),
    )
    .await
}

/// `path.dirname`.
fn dirname(path: &str) -> String {
    match Path::new(path).parent() {
        None => path.to_string(),
        Some(p) if p.as_os_str().is_empty() => ".".to_string(),
        Some(p) => p.to_string_lossy().into_owned(),
    }
}

/// Ends the wine server of a game with these launch `settings`. Best effort: a command that fails is at most a warning.
pub async fn shutdown_wine(steps: &dyn WineShutdownSteps, settings: &Value) {
    let version = &settings["wineVersion"];
    let bottle = settings["wineCrossoverBottle"].as_str().unwrap_or_default();
    let wineserver = version["wineserver"].as_str().filter(|w| !w.is_empty());
    if version["type"] == "crossover" && !bottle.is_empty() {
        if let Some(wineserver) = wineserver {
            // 87-65 (F3): the CrossOver overlay keeps the stored prefix and names its own bottle only here, so the guarded
            // kill ends that bottle's wineserver, not the shared prefix's. Fixed text, no path and no bottle name (84-17).
            if !steps.kill_bottle_wineserver(bottle, wineserver).await {
                steps.warn("The CrossOver bottle wineserver kill did not run to an exit");
            }
            return;
        }
    }
    if let Some(wineserver) = wineserver {
        let prefix = settings["winePrefix"].as_str().unwrap_or_default();
        if steps.spawn_wineserver(wineserver, prefix).await {
            steps.warn(&format!(
                "wineserver -k did not finish within {WINESERVER_KILL_TIMEOUT_MS}ms"
            ));
        }
        return;
    }
    steps
        .run_wine_helper(
            settings,
            vec!["wineboot".to_string(), "-k".to_string()],
            "run",
        )
        .await;
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::path::PathBuf;
    use std::sync::Mutex;

    use serde_json::json;

    use super::*;

    /// Records each command as the kill goldens write it, and answers as scripted.
    #[derive(Default)]
    struct Recording {
        bottle_exits: bool,
        times_out: bool,
        effects: Mutex<Vec<Value>>,
    }

    impl Recording {
        fn record(&self, effect: Value) {
            self.effects.lock().unwrap().push(effect);
        }
    }

    impl WineShutdownSteps for Recording {
        fn kill_bottle_wineserver<'a>(
            &'a self,
            bottle: &'a str,
            wineserver: &'a str,
        ) -> ShutdownFuture<'a, bool> {
            self.record(json!({ "bottle": bottle, "wineserver": wineserver }));
            Box::pin(async move { self.bottle_exits })
        }

        fn spawn_wineserver<'a>(
            &'a self,
            wineserver: &'a str,
            wine_prefix: &'a str,
        ) -> ShutdownFuture<'a, bool> {
            self.record(json!({ "spawn": wineserver, "prefix": wine_prefix }));
            Box::pin(async move { self.times_out })
        }

        fn run_wine_helper<'a>(
            &'a self,
            _settings: &'a Value,
            command_parts: Vec<String>,
            proton_verb: &'static str,
        ) -> ShutdownFuture<'a, ()> {
            self.record(json!({ "wine": command_parts, "protonVerb": proton_verb }));
            Box::pin(async {})
        }

        fn warn(&self, message: &str) {
            self.record(json!({ "warn": message }));
        }
    }

    async fn run(settings: Value, recording: Recording) -> Vec<Value> {
        shutdown_wine(&recording, &settings).await;
        recording.effects.into_inner().unwrap()
    }

    fn settings(kind: &str, bottle: &str, wineserver: &str) -> Value {
        json!({
            "wineCrossoverBottle": bottle,
            "winePrefix": "/prefix",
            "wineVersion": { "type": kind, "wineserver": wineserver },
        })
    }

    fn wineboot() -> Value {
        json!({ "wine": ["wineboot", "-k"], "protonVerb": "run" })
    }

    #[tokio::test]
    async fn a_crossover_bottle_ends_only_its_own_wineserver() {
        let effects = run(
            settings("crossover", "Bottle", "/cx/bin/wineserver"),
            Recording::default(),
        )
        .await;
        assert_eq!(
            effects,
            [
                json!({ "bottle": "Bottle", "wineserver": "/cx/bin/wineserver" }),
                json!({ "warn": "The CrossOver bottle wineserver kill did not run to an exit" }),
            ]
        );
    }

    #[tokio::test]
    async fn a_wineserver_that_does_not_finish_is_a_warning() {
        let recording = Recording {
            times_out: true,
            ..Recording::default()
        };
        let effects = run(settings("wine", "", "/w/wineserver"), recording).await;
        assert_eq!(
            effects,
            [
                json!({ "spawn": "/w/wineserver", "prefix": "/prefix" }),
                json!({ "warn": "wineserver -k did not finish within 15000ms" }),
            ]
        );
    }

    #[tokio::test]
    async fn the_bottle_branch_needs_crossover_a_bottle_and_a_wineserver() {
        // A bottle name on another wine, and CrossOver with no bottle, take the prefix's wineserver.
        for settings in [
            settings("wine", "Bottle", "/w/wineserver"),
            settings("crossover", "", "/w/wineserver"),
        ] {
            let effects = run(settings, Recording::default()).await;
            assert_eq!(
                effects,
                [json!({ "spawn": "/w/wineserver", "prefix": "/prefix" })]
            );
        }
        // With no wineserver there is only wineboot, bottle or not.
        for settings in [
            settings("crossover", "Bottle", ""),
            settings("proton", "", ""),
        ] {
            assert_eq!(run(settings, Recording::default()).await, [wineboot()]);
        }
    }

    /// The fewest recorded shutdowns the kill goldens may hold.
    const RECORDED_FLOOR: usize = 14;

    /// The recorded shutdown's commands, in this test's shape.
    fn recorded(effect: &Value) -> Value {
        if effect["rust"] == "engine_bottle_kill_wineserver" {
            let request = &effect["args"][0];
            assert_eq!(request["timeoutMs"], WINESERVER_KILL_TIMEOUT_MS);
            json!({ "bottle": request["bottleName"], "wineserver": request["wineserverBin"] })
        } else if effect.get("spawn").is_some() {
            assert_eq!(effect["args"], json!(["-k"]));
            assert_eq!(effect["timeout"], WINESERVER_KILL_TIMEOUT_MS);
            json!({ "spawn": effect["spawn"], "prefix": effect["env"]["WINEPREFIX"] })
        } else if effect.get("wine").is_some() {
            assert_eq!(effect["wait"], true);
            json!({ "wine": effect["wine"], "protonVerb": effect["protonVerb"] })
        } else {
            assert_eq!(effect["log"]["level"], "warning", "{effect}");
            assert_eq!(effect["log"]["prefix"], "Backend", "{effect}");
            json!({ "warn": effect["log"]["message"] })
        }
    }

    /// Every GOG and Epic `kill` golden that ran a shutdown: the same settings pick the same command and warning. These
    /// are the goldens `gamelib_app::kill` replays; there the shutdown is one call, and here it is what that call runs.
    #[tokio::test]
    async fn every_recorded_shutdown_replays() {
        let family = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../gamelib-app/tests/fixtures/golden/kill");
        let mut replayed = 0;
        for entry in fs::read_dir(family).unwrap() {
            let path = entry.unwrap().path();
            let golden: Value = serde_json::from_str(&fs::read_to_string(&path).unwrap()).unwrap();
            let Some(effects) = golden["effects"].as_array() else {
                continue;
            };
            let Some(at) = effects.iter().position(|effect| {
                effect["rust"] == "engine_launch_settings_get" && effect.get("reply").is_some()
            }) else {
                continue;
            };
            let ran = &effects[at + 1..];
            let recording = Recording {
                bottle_exits: ran.iter().any(|effect| effect["reply"] == true),
                times_out: ran.iter().any(|effect| effect["reply"]["timedOut"] == true),
                effects: Mutex::default(),
            };
            let expected: Vec<Value> = ran.iter().map(recorded).collect();
            let got = run(effects[at]["reply"].clone(), recording).await;
            assert_eq!(got, expected, "{}", path.display());
            replayed += 1;
        }
        assert!(replayed >= RECORDED_FLOOR, "{replayed} recorded shutdowns");
    }
}
