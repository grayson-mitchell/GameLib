//! The EOS overlay ops on a real process (91-17, D-17, D-28): the crate's ops run `gamelib-legendary-stub` through the
//! production seam (`CallRunnerSeam` over `call_runner`, a `SpawnClass::Helper` child) and these tests prove, from
//! outside, what the golden replay cannot: a probe that ends itself from inside its output handler leaves no process, the
//! enabled probe reads a real pipe, and the destructive `remove` runs a process only for the JSON literal `true`.
//!
//! D-28: nothing here runs a real `eos-overlay` install, remove, enable or disable: the stub replays committed
//! transcripts (the real size probe, two synthetic `info` captures and the synthetic `remove`) and records the argv it was
//! given. A pipe may coalesce chunks, so every assertion is on the final answer and the process, never on per-chunk timing.
#![cfg(feature = "harness")]

#[allow(dead_code)]
mod common;

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use common::*;
use gamelib_core::shutdown::Shutdown;
use gamelib_launch::runner::call_runner::run_abort;
use gamelib_legendary::ctx::{GameWineSettings, LegendaryCtx};
use gamelib_legendary::dispatch;
use gamelib_legendary::testing::ScriptedGameSettings;
use serde_json::{json, Value};

const OVERLAY: &str = "98bc04bc842e4906993fd6d6644ffb8d";

/// Polls `condition` every 10 ms until it holds, failing after `bound`.
async fn wait_for(what: &str, bound: Duration, condition: impl Fn() -> bool) {
    let started = Instant::now();
    while !condition() {
        assert!(started.elapsed() < bound, "timed out waiting for {what}");
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
}

/// The overlay's `current_download_size` in the progress state.
fn overlay_size(ctx: &LegendaryCtx) -> Option<f64> {
    ctx.progress()
        .lock()
        .unwrap()
        .get(OVERLAY)
        .and_then(|state| state.current_download_size())
}

/// A case directory the stub replays and then holds until it is killed: the real size probe's chunks (they end at the
/// `Download size:` line), so the run has printed that line before anything ends it. Every run of the op replays it.
fn held_probe_case(dir: &Path) -> PathBuf {
    let case = dir.join("held-probe");
    std::fs::create_dir_all(&case).unwrap();
    std::fs::copy(
        transcript("eos-install-size-probe").join("chunks.json"),
        case.join("chunks.json"),
    )
    .unwrap();
    std::fs::write(
        case.join("meta.json"),
        json!({ "hold": true, "exit": { "code": 0, "signal": null } }).to_string(),
    )
    .unwrap();
    case
}

/// (a) The install's size probe prints a `Download size:` line and then waits: the op ends it from inside the output
/// handler (the stub pid is gone), sets 247 MiB onto the overlay's progress state, and goes on to the `-y`
/// install, which replays the same held case and is ended here by the abort id, as a cancel from the renderer is. The
/// renderer is told `installing` and then `canceled` (91.1-22: the TS said `done` for a cancel too); the answer carries no
/// error.
#[tokio::test]
async fn the_size_probe_is_ended_from_its_sink_and_the_install_follows() {
    let (rig, emitter, _ui) = Rig::wired(Shutdown::new());
    let case = held_probe_case(rig.tmp.path());
    let args = [rig.host(&case)];

    let install = dispatch("legendary_eos_install", &args, &rig.ctx);
    let driver = async {
        wait_for("the probe stub to start", Duration::from_secs(30), || {
            rig.spawn_count() >= 1
        })
        .await;
        let probe = rig.spawned_pids()[0];
        // The probe ended itself: the second spawn is the `-y` install, begun only after the probe's run ended.
        wait_for("the install stub to start", Duration::from_secs(30), || {
            rig.spawn_count() >= 2
        })
        .await;
        wait_for("the probe stub to end", Duration::from_secs(20), || {
            !pid_alive(probe)
        })
        .await;
        let install_pid = rig.spawned_pids()[1];
        assert!(pid_alive(install_pid), "the install stub is not running");
        // The probe's size is on the overlay's state in MiB before the `-y` run prints anything (91.1-22: one unit in the one
        // field), and that run's own `Download size:` line then sets the same figure.
        wait_for(
            "the install run's own size line",
            Duration::from_secs(30),
            || overlay_size(&rig.ctx) == Some(247.0),
        )
        .await;
        // The `-y` run is not a probe: only the abort id (the renderer's cancel) ends it.
        let started = Instant::now();
        while !run_abort(&rig.ctx.launch, OVERLAY) {
            assert!(
                started.elapsed() < Duration::from_secs(30),
                "no run to cancel"
            );
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        (probe, install_pid)
    };
    let (answer, (probe, install_pid)) = tokio::join!(install, driver);

    assert_eq!(
        answer,
        Ok(Value::Null),
        "a cancelled install returns no error"
    );
    wait_for("the install stub to end", Duration::from_secs(20), || {
        !pid_alive(install_pid) && !pid_alive(probe)
    })
    .await;
    let record = rig.recorded();
    let argv = record["argv"].as_array().unwrap();
    assert_eq!(
        argv[..3],
        [json!("eos-overlay"), json!("install"), json!("-y")],
        "the last run is the -y install"
    );
    let statuses: Vec<Value> = emitter
        .pushed()
        .into_iter()
        .filter(|(channel, _)| channel == "gameStatusUpdate")
        .map(|(_, args)| args[0]["status"].clone())
        .collect();
    assert_eq!(statuses, vec![json!("installing"), json!("canceled")]);
    assert_eq!(overlay_size(&rig.ctx), Some(247.0));
}

/// (b) The enabled probe over a real pipe: `Overlay enabled: Yes` answers true and `No` false, each ended from the
/// handler, and the command carries no `--prefix` (no app name, and not a Linux game with a prefix either).
#[tokio::test]
async fn the_enabled_probe_reads_yes_and_no_from_the_real_output() {
    for (case, want) in [
        ("eos-info-enabled-yes", true),
        ("eos-info-enabled-no", false),
    ] {
        let rig = Rig::new();
        let args = [json!({}), rig.host(&transcript(case))];
        let answer = dispatch("legendary_eos_is_enabled", &args, &rig.ctx).await;
        assert_eq!(answer, Ok(Value::Bool(want)), "{case}");
        assert_eq!(rig.spawn_count(), 1, "{case}");
        assert_eq!(rig.recorded()["argv"], json!(["eos-overlay", "info"]));
        // PROBE EDGE (idempotency, D-54): asked again over the same case the probe answers the same, and holds nothing between runs.
        let again = dispatch("legendary_eos_is_enabled", &args, &rig.ctx).await;
        assert_eq!(again, answer, "{case}: the second ask answered differently");
        assert_eq!(rig.spawn_count(), 2, "{case}");
    }
}

/// (c) D-07 on a real process: a Linux game's prefix comes only through the settings seam. With the seam at its default
/// the op answers the fixed `settings-unavailable` and spawns nothing; with a valid prefix `--prefix` reaches the argv; a
/// folder without `user.reg` answers false and spawns nothing; a proton prefix is its `pfx` folder.
#[tokio::test]
async fn the_linux_prefix_comes_through_the_settings_seam() {
    let app = "a65a0afe57db4cd1ae1d3f38e5c536a2";
    let rig = Rig::new();
    let args = [
        json!({ "appName": app }),
        rig.host(&transcript("eos-info-enabled-yes")),
    ];
    assert_eq!(
        dispatch("legendary_eos_is_enabled", &args, &rig.ctx).await,
        Err("legendary_eos_is_enabled:settings-unavailable".to_string())
    );
    assert_eq!(rig.spawn_count(), 0, "the unavailable seam ran something");

    let wine = rig.home.root().join("prefixes").join("wine");
    let proton = rig.home.root().join("prefixes").join("proton");
    std::fs::create_dir_all(&wine).unwrap();
    std::fs::create_dir_all(proton.join("pfx")).unwrap();
    std::fs::write(wine.join("user.reg"), "WINE REGISTRY Version 2\n").unwrap();
    std::fs::write(
        proton.join("pfx").join("user.reg"),
        "WINE REGISTRY Version 2\n",
    )
    .unwrap();
    let with = |prefix: &Path, proton: bool| -> LegendaryCtx {
        rig.ctx
            .clone()
            .with_game_settings(Arc::new(ScriptedGameSettings::new().with(
                app,
                GameWineSettings {
                    wine_prefix: Some(prefix.to_string_lossy().into_owned()),
                    proton: Some(proton),
                },
            )))
    };

    let ctx = with(&wine, false);
    assert_eq!(
        dispatch("legendary_eos_is_enabled", &args, &ctx).await,
        Ok(Value::Bool(true))
    );
    assert_eq!(
        rig.recorded()["argv"],
        json!(["eos-overlay", "info", "--prefix", wine.to_string_lossy()])
    );

    let ctx = with(&proton, true);
    assert_eq!(
        dispatch("legendary_eos_is_enabled", &args, &ctx).await,
        Ok(Value::Bool(true))
    );
    assert_eq!(
        rig.recorded()["argv"],
        json!([
            "eos-overlay",
            "info",
            "--prefix",
            // The rig pins Linux, so the product joins `pfx` with `/` (`join_path(false, ..)`), never the host
            // separator: `proton.join("pfx")` would expect `\pfx` on a Windows host.
            format!("{}/pfx", proton.to_string_lossy())
        ])
    );

    // A folder with no `user.reg` is not a prefix: false, and nothing runs.
    let spawned = rig.spawn_count();
    let empty = rig.home.root().join("prefixes").join("empty");
    std::fs::create_dir_all(&empty).unwrap();
    let ctx = with(&empty, false);
    assert_eq!(
        dispatch("legendary_eos_is_enabled", &args, &ctx).await,
        Ok(Value::Bool(false))
    );
    assert_eq!(
        rig.spawn_count(),
        spawned,
        "an invalid prefix ran something"
    );
}

/// (d) T-91-39: the destructive remove runs a process only for the JSON literal `true`. `"true"`, `1`, `null`, `false`,
/// an object and an absent confirmation each answer false and leave the stub unspawned; `true` spawns it once, with
/// `eos-overlay remove -y`.
#[tokio::test]
async fn remove_runs_a_process_only_for_the_literal_true() {
    let rig = Rig::new();
    let host = rig.host(&transcript("eos-remove"));
    let refusals: Vec<(&str, Value)> = vec![
        ("the string true", json!({ "confirmed": "true" })),
        ("the number 1", json!({ "confirmed": 1 })),
        ("null", json!({ "confirmed": null })),
        ("false", json!({ "confirmed": false })),
        ("an object", json!({ "confirmed": {} })),
        ("nothing", json!({})),
    ];
    for (what, wire) in refusals {
        let answer = dispatch("legendary_eos_remove", &[wire, host.clone()], &rig.ctx).await;
        assert_eq!(answer, Ok(Value::Bool(false)), "{what}");
        assert_eq!(rig.spawn_count(), 0, "{what} reached a run");
    }
    // A malformed argument is refused before anything runs, whatever it holds.
    assert_eq!(
        dispatch(
            "legendary_eos_remove",
            &[json!({ "confirmed": true, "extra": 1 }), host.clone()],
            &rig.ctx
        )
        .await,
        Err("legendary_eos_remove:bad-args".to_string())
    );
    assert_eq!(rig.spawn_count(), 0);

    let answer = dispatch(
        "legendary_eos_remove",
        &[json!({ "confirmed": true }), host],
        &rig.ctx,
    )
    .await;
    assert_eq!(answer, Ok(Value::Bool(true)));
    assert_eq!(rig.spawn_count(), 1, "the literal true runs exactly once");
    assert_eq!(
        rig.recorded()["argv"],
        json!(["eos-overlay", "remove", "-y"])
    );
}
