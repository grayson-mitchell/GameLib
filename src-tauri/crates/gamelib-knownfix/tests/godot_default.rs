//! The Godot default end to end over a recording `reg add`: which launches get nvapi64 disabled, and that nothing is
//! written for any other. Every path is under a gamelib_testutil FakeHome (D-22).

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use gamelib_core::clock::SystemClock;
use gamelib_core::shutdown::Shutdown;
use gamelib_engine::ctx::{EngineCtx, EnginePaths, Platform};
use gamelib_engine::testing::RecordingLog;
use gamelib_knownfix::ctx::KnownFixCtx;
use gamelib_knownfix::godot::apply_launch_default_with;
use gamelib_knownfix::registry::{RegistryRun, RegistryRunOutcome, RunFuture};
use gamelib_knownfix::types::Runner;
use gamelib_knownfix::CancellationToken;
use gamelib_store::host::StoreHost;
use gamelib_testutil::FakeHome;
use serde_json::{json, Value};

const GODOT: &str = "MZ..Godot Engine v4.7..nvapi_QueryInterface..";

#[derive(Default)]
struct Recorded(Mutex<Vec<Vec<String>>>);

impl RegistryRun for Recorded {
    fn run(&self, parts: Vec<String>, _: CancellationToken) -> RunFuture<'_> {
        self.0.lock().unwrap().push(parts);
        Box::pin(async { RegistryRunOutcome::Code(Some(0)) })
    }
}

struct Rig {
    home: FakeHome,
    ctx: KnownFixCtx,
    log: Arc<RecordingLog>,
}

impl Rig {
    fn new() -> Rig {
        let home = FakeHome::new("knownfix-godot-");
        let root = home.root().to_path_buf();
        let log = Arc::new(RecordingLog::new());
        let engine = EngineCtx::new(
            Arc::new(StoreHost::new()),
            Arc::new(SystemClock),
            Platform::Mac,
            EnginePaths {
                app_folder: root.join("app"),
                user_data: root.join("app"),
                tools_path: root.join("app").join("tools"),
                user_home: root.clone(),
                temp: root.join("tmp"),
            },
            Shutdown::new(),
        )
        .with_log(log.clone());
        let ctx = KnownFixCtx::new(Arc::new(engine), None, "https://relay.test", "0");
        std::fs::create_dir_all(&ctx.paths.local).unwrap();
        Rig { home, ctx, log }
    }

    fn write(&self, path: &str, text: &str) -> PathBuf {
        let path = self.home.root().join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, text).unwrap();
        path
    }

    /// The `reg add` argvs one Epic launch of `program` runs with a wine of type `wine`.
    fn launch(&self, program: &Path, wine: &str) -> Vec<Vec<String>> {
        let settings: Value = json!({
            "wineVersion": { "type": wine, "bin": "/wine", "name": "w" },
            "wineCrossoverBottle": "B",
            "winePrefix": self.home.root().join("prefix"),
        });
        let run = Recorded::default();
        tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap()
            .block_on(apply_launch_default_with(
                &self.ctx,
                "app1",
                Runner::Legendary,
                &settings,
                Some(program),
                &run,
            ));
        run.0.into_inner().unwrap()
    }
}

const USER_REG: &str = "Library/Application Support/CrossOver/Bottles/B/user.reg";

#[test]
fn a_godot_game_under_crossover_gets_one_override_for_its_own_exe() {
    let rig = Rig::new();
    let exe = rig.write("games/My Game.exe", GODOT);
    rig.write(USER_REG, "WINE REGISTRY Version 2\n#arch=win64\n");
    let runs = rig.launch(&exe, "crossover");
    assert_eq!(
        runs,
        [[
            "reg",
            "add",
            "HKCU\\Software\\Wine\\AppDefaults\\My Game.exe\\DllOverrides",
            "/v",
            "nvapi64",
            "/t",
            "REG_SZ",
            "/d",
            "",
            "/reg:64",
            "/f"
        ]]
    );
    let lines = format!("{:?}", rig.log.lines());
    assert!(lines.contains("Godot game under CrossOver"), "{lines}");
    // The bottle once it holds the value: nothing to write.
    rig.write(
        USER_REG,
        "WINE REGISTRY Version 2\n#arch=win64\n\n[Software\\\\Wine\\\\AppDefaults\\\\My Game.exe\\\\DllOverrides] 1\n\"nvapi64\"=\"\"\n",
    );
    assert!(rig.launch(&exe, "crossover").is_empty());
}

#[test]
fn another_engine_another_wine_and_a_missing_program_get_nothing() {
    let rig = Rig::new();
    let unreal = rig.write("games/Unreal.exe", "MZ..nvapi_QueryInterface..");
    assert!(rig.launch(&unreal, "crossover").is_empty());
    let godot = rig.write("games/Godot.exe", GODOT);
    assert!(rig.launch(&godot, "wine").is_empty());
    let native = rig.write("games/Godot.x86_64", GODOT);
    assert!(rig.launch(&native, "crossover").is_empty());
    assert!(rig
        .launch(&rig.home.root().join("gone.exe"), "crossover")
        .is_empty());
    assert!(rig.log.lines().is_empty(), "{:?}", rig.log.lines());
}

#[test]
fn the_players_own_override_and_the_games_profile_win() {
    let rig = Rig::new();
    let exe = rig.write("games/Godot.exe", GODOT);
    rig.write(
        USER_REG,
        "WINE REGISTRY Version 2\n\n[Software\\\\Wine\\\\DllOverrides] 1\n\"nvapi64\"=\"builtin\"\n",
    );
    assert!(rig.launch(&exe, "crossover").is_empty());
    rig.write(USER_REG, "WINE REGISTRY Version 2\n");
    std::fs::write(
        rig.ctx.paths.local.join("app1-epic.profile.json"),
        r#"{"title":"t","dllOverrides":[{"exe":"godot.exe","dlls":{"nvapi64":"builtin"}}]}"#,
    )
    .unwrap();
    assert!(rig.launch(&exe, "crossover").is_empty());
}
