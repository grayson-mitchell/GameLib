//! The scripts of a Steam game GameLib starts itself (quick 261229-txd), against a real child on a fresh `FakeHome`. Unix
//! only: the scripts are `/bin/sh`.
#![cfg(unix)]

mod common;

use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use common::*;
use gamelib_engine::ctx::Platform;
use gamelib_engine::testing::RecordingLog;
use gamelib_launch::ctx::LaunchCtx;
use gamelib_launch::funnel::steam_scripts::{run_steam_script, SteamScriptFacts};
use gamelib_launch::prepare::dialogs::testing::ScriptedDialogs;
use gamelib_launch::runner::call_runner::RunnerHost;
use gamelib_launch::runner::script::{ScriptStage, SCRIPT_MISSING};
use gamelib_proc::SpecProcRunner;
use serde_json::{json, Value};

const APP: &str = "333300";

struct Setup {
    rig: Rig,
    ctx: LaunchCtx,
    dialogs: Arc<ScriptedDialogs>,
}

/// A profile whose game settings hold `settings` for [`APP`].
fn setup(settings: Value) -> Setup {
    let rig = Rig::new();
    let dialogs = Arc::new(ScriptedDialogs::default());
    let mut ctx = rig
        .launch_ctx(
            Platform::Linux,
            Arc::new(SpecProcRunner),
            Arc::new(RecordingLog::new()),
        )
        .with_log_sink(Arc::new(RecordingLogSink::default()));
    ctx.dialogs = Some(dialogs.clone());
    let dir = rig.app_folder().join("GamesConfig");
    std::fs::create_dir_all(&dir).unwrap();
    let doc = json!({ APP: settings, "version": "v0", "explicit": true });
    std::fs::write(dir.join(format!("{APP}.json")), doc.to_string()).unwrap();
    Setup { rig, ctx, dialogs }
}

fn run(s: &Setup, stage: ScriptStage, install_path: &Path) -> Result<(), String> {
    let facts = SteamScriptFacts {
        game_info: json!({
            "app_name": APP, "title": "ADOM", "runner": "steam",
            "install": { "install_path": install_path },
        }),
        prefix: Some("/bottles/adom".to_string()),
    };
    let host = RunnerHost {
        env: s.rig.pinned_env(),
        path: String::new(),
    };
    runtime().block_on(run_steam_script(&s.ctx, &host, stage, APP, &facts))
}

fn script(dir: &Path, out: &Path) -> String {
    let path = dir.join("script.sh");
    let body = format!(
        "#!/bin/sh\necho \"$HEROIC_GAME_SCRIPT_STAGE $HEROIC_GAME_APP_NAME $HEROIC_GAME_RUNNER $HEROIC_GAME_PREFIX $HEROIC_GAME_TITLE\" >> '{}'\n",
        out.display()
    );
    std::fs::write(&path, body).unwrap();
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
    path.to_string_lossy().into_owned()
}

#[test]
fn both_stored_scripts_run_with_the_games_facts_even_when_its_folder_is_gone() {
    let place = tempfile_dir();
    let out = place.join("out.txt");
    let path = script(&place, &out);
    let s = setup(json!({ "beforeLaunchScriptPath": path, "afterLaunchScriptPath": path }));
    assert_eq!(run(&s, ScriptStage::Before, s.rig.root()), Ok(()));
    assert_eq!(
        run(&s, ScriptStage::After, Path::new("/nonexistent/adom")),
        Ok(())
    );
    assert_eq!(
        std::fs::read_to_string(&out).unwrap(),
        "before 333300 steam /bottles/adom ADOM\nafter 333300 steam /bottles/adom ADOM\n"
    );
    std::fs::remove_dir_all(&place).unwrap();
}

#[test]
fn a_game_with_no_script_runs_none() {
    let s = setup(json!({}));
    assert_eq!(run(&s, ScriptStage::Before, s.rig.root()), Ok(()));
    assert_eq!(run(&s, ScriptStage::After, s.rig.root()), Ok(()));
}

#[test]
fn a_missing_before_script_fails_and_tells_the_user_and_a_missing_after_script_only_fails() {
    let s = setup(json!({
        "beforeLaunchScriptPath": "/nonexistent/b.sh", "afterLaunchScriptPath": "/nonexistent/a.sh",
    }));
    let missing = Err(SCRIPT_MISSING.to_string());
    assert_eq!(run(&s, ScriptStage::After, s.rig.root()), missing);
    assert_eq!(run(&s, ScriptStage::Before, s.rig.root()), missing);
    for _ in 0..200 {
        if !s.dialogs.asked().is_empty() {
            break;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    let asked = s.dialogs.asked();
    assert_eq!(asked.len(), 1);
    assert!(asked[0].message.contains("/nonexistent/b.sh"));
}

/// A folder of this test's own, outside the profile.
fn tempfile_dir() -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("gamelib-steam-scripts-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}
