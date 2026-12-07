//! RF1 of the 87-69 live gate, at the desk (87-72 Task 1): the two CrossOver branches of the engine step,
//! side by side, from `engine_launch_select` to the `launchSettings` the TS launch spawns with.
//!
//! RF1: CrossOver launches started by GameLib exit within one to two seconds on the plain `cx-healthy` branch
//! while the single launch right after a pinned-to-crossover restore ran normally. The two branches reach
//! `engine_launch_select` with the same stored settings and differ only in what the bottle's marker says, so
//! this file builds the re-run 1 settings shape (stored `wineVersion` a `wine` named `Default Wine - Not
//! Found`, `wineCrossoverBottle` the per-game bottle, `winePrefix` the shared default prefix, the engine on
//! Automatic) over a healthy CrossOver and asserts what a CrossOver launch needs from the reply, for each
//! branch, and that the two branches' spawn-relevant fields are equal.
//!
//! H1 of the debug record (the plain branch's overlay differs from the restore branch's in a field the spawn
//! needs) is what these cases settle. Both branches build `launchSettings` through the same function
//! (`build_crossover_game_settings` over `get_launch_settings`), so every invariant here holds at HEAD and
//! none is committed in its expected-to-fail form. The restore branch's switch is scripted (`prepare` is the
//! engine switch's own golden, 87-38); what is asserted of it is the settings it is handed, because only a
//! switch to CrossOver reads them and they must be the launch's.
//!
//! The cause 87-72 named is state, not settings: the plain branch's own `--demo-status` probe boots the bottle's
//! wineserver and nothing stops it, so the launch meets a warm server (the restore branch's switch kills it
//! first). The last cases pin the 87-77 fix: the plain branch stops that server before it hands the launch
//! over, unless a game is running in the bottle.
//!
//! The last cases are the twin of that fix for an AUTOMATIC fallback to the built-in engine (debug
//! `rust-nonsteam-fallback-relaunch`, the Steam bridge's `7806116fd`): the same probe boots the same bottle's
//! CrossOver wineserver, the pinned Wine-Staging client then meets it in the same prefix and exits at once
//! (`version mismatch 1809/965`, reproduced by hand on the Steam side), and the engine switch stops it only on
//! launch 1 (marker crossover -> pin). A relaunch finds the marker already on the pin.
//!
//! POSIX only, like the other engine goldens: the fake profile lays CrossOver and the bottles out as real
//! files.
#![cfg(unix)]

mod common;

use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::sync::{Arc, Mutex};

use gamelib_core::emitter::FrontendEmitter;
use gamelib_core::process::{SpecOutput, SpecRunner};
use gamelib_engine::bottles::per_game::{EnsureArgs, EnsureOutcome};
use gamelib_engine::bottles::switch::{PrepareArgs, PrepareOutcome, PrepareResult};
use gamelib_engine::config::EffectiveEngine;
use gamelib_engine::crossover::locate::CrossoverLocator;
use gamelib_engine::ctx::EngineCtx;
use gamelib_engine::decision::launch::{DecideArgs, LaunchDecision};
use gamelib_engine::decision::preflight::ProbeTuning;
use gamelib_engine::dispatch;
use gamelib_engine::fallback::ensure::PinnedEngineResult;
use gamelib_engine::game_engine::per_game_bottle_name;
use gamelib_engine::launch::step::{
    select_engine_for_launch, CtxStepDeps, Fut, GameRef, Purpose, SelectArgs, SelectKind, StepDeps,
};
use gamelib_engine::pins::EnginePin;
use gamelib_engine::testing::{RecordingLog, ScriptedSpecRunner};
use serde_json::{json, Value};

use common::Profile;

const RUNNER: &str = "legendary";
/// Trash Goblin's Epic app name (the re-run 1 game).
const APP: &str = "54f7949350c949c6a2c47f12e7b15636";
const TITLE: &str = "Trash Goblin";
const BIN_REL: &str = "Applications/CrossOver.app/Contents/SharedSupport/CrossOver/bin";
const BUILD: &str = "26.3.0.39832";

/// An emitter nobody listens to: the status pushes of a switch are not what these cases read.
struct Silent;

impl FrontendEmitter for Silent {
    fn emit(&self, _channel: &str, _args: Vec<Value>) {}
}

fn write_file(path: &Path, mode: u32) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, "").unwrap();
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode)).unwrap();
}

fn ok(stdout: &str) -> SpecOutput {
    SpecOutput {
        code: Some(0),
        stdout: stdout.to_string(),
        ..SpecOutput::default()
    }
}

/// The settings `launcher.ts` sends for the re-run 1 game: the stored ones, as the step's request carries them,
/// with the game's stored `engineOverride` named (the re-run 1 game is on `automatic`).
fn stored_settings_for(profile: &Profile, bottle: &str, override_id: &str) -> Value {
    json!({
        "wineVersion": {"type": "wine", "name": "Default Wine - Not Found", "bin": ""},
        "wineCrossoverBottle": bottle,
        "winePrefix": profile.root().join("Games/GameLib/Prefixes/shared").to_string_lossy(),
        "engineOverride": override_id,
    })
}

struct Rig {
    profile: Profile,
    ctx: EngineCtx,
    runner: Arc<ScriptedSpecRunner>,
    bottle: String,
    /// The game's stored `engineOverride`.
    override_id: &'static str,
}

/// How a rig differs from the healthy-CrossOver default of [`rig`].
struct Setup<'a> {
    /// The fixture bottle laid down as the game's own bottle.
    marker: &'a str,
    /// What the scripted `wine --demo-status` prints.
    probe: &'a str,
    /// The game's stored `engineOverride`.
    override_id: &'static str,
    /// Whether a CrossOver install is laid down at all (`false` is the `cx-missing` pre-flight).
    crossover: bool,
    /// Whether the current pinned engine is installed (a fallback launch needs it, or it would download).
    pin_installed: bool,
}

impl<'a> Setup<'a> {
    fn new(marker: &'a str) -> Setup<'a> {
        Setup {
            marker,
            probe: "Standard version\n",
            override_id: "automatic",
            crossover: true,
            pin_installed: false,
        }
    }
}

/// A fake profile with a healthy CrossOver (real files, a scripted `--demo-status` and build read), the
/// game's own bottle laid down from `marker_fixture`, and the stored game config on disk.
fn rig(marker_fixture: &str) -> Rig {
    rig_with(&Setup::new(marker_fixture))
}

fn rig_with(setup: &Setup<'_>) -> Rig {
    let profile = Profile::new();
    let bottle = per_game_bottle_name(RUNNER, APP).expect("a clean per-game bottle name");
    profile.build_bottle_as(setup.marker, &bottle);

    let bin_dir = profile.root().join(BIN_REL);
    if setup.crossover {
        write_file(&bin_dir.join("cxbottle"), 0o644);
        write_file(&bin_dir.join("wine"), 0o755);
        write_file(&bin_dir.join("wineserver"), 0o755);
    }

    let config = profile.app_folder.join("GamesConfig");
    std::fs::create_dir_all(&config).unwrap();
    std::fs::write(
        config.join(format!("{APP}.json")),
        serde_json::to_vec(
            &json!({ APP: stored_settings_for(&profile, &bottle, setup.override_id) }),
        )
        .unwrap(),
    )
    .unwrap();
    if setup.pin_installed {
        profile.build_engines("installed");
    }
    std::fs::create_dir_all(profile.tools.join("steam-engines")).unwrap();
    std::fs::create_dir_all(profile.root().join("tmp")).unwrap();

    let base_env: Vec<(String, String)> = profile
        .home
        .env()
        .into_iter()
        .map(|(k, v)| (k.to_string(), v.to_string_lossy().into_owned()))
        .collect();
    let wine = bin_dir.join("wine").to_string_lossy().into_owned();
    let runner = Arc::new(
        ScriptedSpecRunner::new(base_env)
            .on(&wine, &["--demo-status"], ok(setup.probe))
            .on_program("/usr/bin/plutil", ok(&format!("{BUILD}\n")))
            .on_program(&bin_dir.join("wineserver").to_string_lossy(), ok("")),
    );
    let log = Arc::new(RecordingLog::new());
    let proc: Arc<dyn SpecRunner> = runner.clone();
    let mut ctx = profile.ctx_with(log, Some(proc));
    ctx.emitter = Arc::new(Silent);
    ctx.crossover_locator = CrossoverLocator::with_system_applications(
        profile
            .root()
            .join("no-system-applications")
            .to_string_lossy()
            .into_owned(),
    );
    ctx.set_online(true);
    Rig {
        profile,
        ctx,
        runner,
        bottle,
        override_id: setup.override_id,
    }
}

/// The request `launcher.ts` sends: the stored settings, online.
fn request(rig: &Rig) -> Value {
    json!({
        "runner": RUNNER,
        "appName": APP,
        "title": TITLE,
        "installPath": rig.profile.root().join("Games/Trash Goblin").to_string_lossy(),
        "platform": "Windows",
        "isNative": false,
        "settings": stored_settings_for(&rig.profile, &rig.bottle, rig.override_id),
        "offline": false,
    })
}

fn select_args(rig: &Rig) -> SelectArgs {
    SelectArgs {
        runner: RUNNER.to_string(),
        app_name: APP.to_string(),
        title: TITLE.to_string(),
        install_path: Some(
            rig.profile
                .root()
                .join("Games/Trash Goblin")
                .to_string_lossy()
                .into_owned(),
        ),
        platform: Some("Windows".to_string()),
        is_native: false,
        settings: stored_settings_for(&rig.profile, &rig.bottle, rig.override_id),
        offline: false,
        purpose: Purpose::Launch,
    }
}

/// The step's collaborators with the engine switch scripted: everything else is the real function. It records
/// the settings the switch is handed (`crossover_settings`) and answers a switch that worked.
struct ScriptedSwitch {
    real: CtxStepDeps,
    handed: Mutex<Vec<Value>>,
}

impl StepDeps for ScriptedSwitch {
    fn read_effective(&self, ctx: &EngineCtx, game: &GameRef<'_>) -> EffectiveEngine {
        self.real.read_effective(ctx, game)
    }

    fn is_provisioned(&self, ctx: &EngineCtx, bottle_name: &str) -> bool {
        self.real.is_provisioned(ctx, bottle_name)
    }

    fn ensure_game_bottle<'a>(
        &'a self,
        ctx: &'a EngineCtx,
        args: &'a EnsureArgs,
    ) -> Fut<'a, EnsureOutcome> {
        self.real.ensure_game_bottle(ctx, args)
    }

    fn ensure_pinned<'a>(
        &'a self,
        ctx: &'a EngineCtx,
        pin: &'a EnginePin,
        game: &'a GameRef<'a>,
    ) -> Fut<'a, PinnedEngineResult> {
        self.real.ensure_pinned(ctx, pin, game)
    }

    fn prepare<'a>(
        &'a self,
        _ctx: &'a EngineCtx,
        args: PrepareArgs,
        _game: &'a GameRef<'a>,
    ) -> Fut<'a, PrepareResult> {
        self.handed
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .push(args.crossover_settings.clone());
        Box::pin(async move {
            PrepareResult {
                outcome: PrepareOutcome::Prepared,
                switched: true,
                selection: Some(args.next.clone()),
            }
        })
    }

    fn decide<'a>(
        &'a self,
        ctx: &'a EngineCtx,
        args: DecideArgs,
    ) -> Fut<'a, Result<LaunchDecision, &'static str>> {
        self.real.decide(ctx, args)
    }

    fn probe_tuning(&self) -> ProbeTuning {
        ProbeTuning {
            retry_settle_ms: Some(0),
            ..self.real.probe_tuning()
        }
    }
}

/// What both branches hand the launch, with the fake profile's root as `/test/home`. `gamelib-wine/tests/crossover_env.rs`
/// copies this literal (with its own fake root) as its fixture, so a change here that file does not follow is a drift to fix there.
const RECORDED_SPAWN_SHAPE: &str = r#"{
  "wineVersion": {
    "type": "crossover",
    "bin": "/test/home/Applications/CrossOver.app/Contents/SharedSupport/CrossOver/bin/wine",
    "name": "CrossOver 26.3.0.39832",
    "wineserver": "/test/home/Applications/CrossOver.app/Contents/SharedSupport/CrossOver/bin/wineserver"
  },
  "wineCrossoverBottle": "GameLib-legendary-54f7949350c949c6a2c47f12e7b15636",
  "winePrefix": "/test/home/Games/GameLib/Prefixes/shared",
  "engineOverride": "automatic"
}"#;

/// The spawn-relevant fields of a reply's `launchSettings`: what the TS launch builds its wine binary, its
/// bottle and its prefix from. The fake root is `/test/home`, so the two branches (two profiles) compare.
fn spawn_shape(rig: &Rig, settings: &Value) -> Value {
    let text = serde_json::to_string(&json!({
        "wineVersion": settings["wineVersion"],
        "wineCrossoverBottle": settings["wineCrossoverBottle"],
        "winePrefix": settings["winePrefix"],
        "engineOverride": settings["engineOverride"],
    }))
    .unwrap();
    let root = rig.profile.root().to_string_lossy().into_owned();
    serde_json::from_str(&text.replace(&root, "/test/home")).unwrap()
}

/// The invariants a CrossOver launch needs from the reply (H1): kind `use`, a CrossOver wine under the
/// CrossOver install's bin dir, the per-game bottle.
fn assert_crossover_launch_shape(rig: &Rig, reply: &Value, branch: &str) {
    assert_eq!(reply["kind"], "use", "{branch}: reply: {reply}");
    assert_eq!(
        reply["selection"]["kind"], "crossover",
        "{branch}: selection: {}",
        reply["selection"]
    );
    assert_eq!(
        reply["selection"]["reason"], "cx-healthy",
        "{branch}: selection: {}",
        reply["selection"]
    );
    let settings = &reply["launchSettings"];
    assert_eq!(
        settings["wineVersion"]["type"], "crossover",
        "{branch}: launchSettings.wineVersion.type: {settings}"
    );
    let bin_dir = rig.profile.root().join(BIN_REL);
    let want_bin = bin_dir.join("wine").to_string_lossy().into_owned();
    assert_eq!(
        settings["wineVersion"]["bin"], want_bin,
        "{branch}: launchSettings.wineVersion.bin is not CrossOver's wine"
    );
    assert_eq!(
        settings["wineVersion"]["wineserver"],
        bin_dir.join("wineserver").to_string_lossy().as_ref(),
        "{branch}: launchSettings.wineVersion.wineserver is not CrossOver's wineserver"
    );
    assert_eq!(
        settings["wineCrossoverBottle"], rig.bottle,
        "{branch}: launchSettings.wineCrossoverBottle is not the per-game bottle"
    );
}

/// The plain branch: the bottle's marker already says CrossOver, so nothing switches.
async fn plain_branch() -> (Rig, Value) {
    let rig = rig("fx-crossover-marker");
    let reply = dispatch("engine_launch_select", &[request(&rig)], &rig.ctx)
        .await
        .expect("the step answers");
    (rig, reply)
}

/// The restore branch: the marker says a pinned engine, so the switch back to CrossOver runs (scripted), and
/// the settings it is handed are recorded.
async fn restore_branch() -> (Rig, Value, Vec<Value>) {
    let rig = rig("fx-pinned-current");
    let deps = ScriptedSwitch {
        real: CtxStepDeps,
        handed: Mutex::new(Vec::new()),
    };
    let reply = select_engine_for_launch(&rig.ctx, &deps, &select_args(&rig)).await;
    assert_eq!(reply.kind, SelectKind::Use, "restore branch: {reply:?}");
    let handed = deps
        .handed
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .clone();
    (rig, reply.to_value(), handed)
}

#[tokio::test]
async fn the_plain_cx_healthy_branch_hands_the_launch_a_crossover_wine_and_the_game_bottle() {
    let (rig, reply) = plain_branch().await;
    assert_crossover_launch_shape(&rig, &reply, "plain");
    assert!(
        rig.runner.unscripted().is_empty(),
        "no spawn the case did not script: {:?}",
        rig.runner.unscripted()
    );
}

#[tokio::test]
async fn the_restore_branch_hands_the_launch_a_crossover_wine_and_the_game_bottle() {
    let (rig, reply, handed) = restore_branch().await;
    assert_crossover_launch_shape(&rig, &reply, "restore");
    assert_eq!(handed.len(), 1, "the switch ran once: {handed:?}");
}

#[tokio::test]
async fn the_two_branches_hand_the_launch_the_same_spawn_relevant_fields() {
    // H1: if the two branches differed in wine binary, bottle, prefix or wine type, the plain launch would
    // spawn something the restore launch does not. They are equal, field for field.
    let (plain_rig, plain) = plain_branch().await;
    let (restore_rig, restore, _) = restore_branch().await;
    assert_eq!(
        spawn_shape(&plain_rig, &plain["launchSettings"]),
        spawn_shape(&restore_rig, &restore["launchSettings"]),
        "the plain and restore branches disagree on a spawn-relevant field"
    );
}

#[tokio::test]
async fn both_branches_hand_the_launch_the_shape_the_ts_fixtures_copy() {
    let want: Value = serde_json::from_str(RECORDED_SPAWN_SHAPE).unwrap();
    let (plain_rig, plain) = plain_branch().await;
    assert_eq!(
        spawn_shape(&plain_rig, &plain["launchSettings"]),
        want,
        "plain branch"
    );
    let (restore_rig, restore, _) = restore_branch().await;
    assert_eq!(
        spawn_shape(&restore_rig, &restore["launchSettings"]),
        want,
        "restore branch"
    );
}

#[tokio::test]
async fn the_restore_switch_is_handed_the_settings_the_launch_runs_with() {
    // Only a switch to CrossOver reads `crossover_settings`; a restore that runs with other settings than the
    // launch would reset the bottle to something the launch then does not use.
    let (_rig, reply, handed) = restore_branch().await;
    assert_eq!(handed.len(), 1, "the switch ran once: {handed:?}");
    assert_eq!(handed[0], reply["launchSettings"]);
}

#[tokio::test]
async fn both_branches_keep_the_stored_shared_prefix_and_never_write_it_to_the_game_config() {
    // Recorded, not demanded: the overlay leaves `winePrefix` the shared default prefix on both branches. The
    // CrossOver env reads `wineCrossoverBottle` and never `winePrefix` (see gamelib-wine/tests/crossover_env.rs);
    // the nile launch passes `--wine-prefix <winePrefix>` all the same (H2, the debug record).
    let (plain_rig, plain) = plain_branch().await;
    let (restore_rig, restore, _) = restore_branch().await;
    for (rig, reply, branch) in [
        (&plain_rig, &plain, "plain"),
        (&restore_rig, &restore, "restore"),
    ] {
        let shared = rig
            .profile
            .root()
            .join("Games/GameLib/Prefixes/shared")
            .to_string_lossy()
            .into_owned();
        assert_eq!(
            reply["launchSettings"]["winePrefix"], shared,
            "{branch}: winePrefix"
        );
        let stored: Value = common::read_json(
            &rig.profile
                .app_folder
                .join("GamesConfig")
                .join(format!("{APP}.json")),
        );
        assert_eq!(
            stored[APP]["wineVersion"]["type"], "wine",
            "{branch}: the overlay must never be written to the game's config"
        );
    }
}

/// The `wineserver -k` spawns a case recorded: what `kill_bottle_wineserver` runs.
fn wineserver_kills(rig: &Rig) -> Vec<gamelib_engine::testing::RecordedSpawn> {
    rig.runner
        .spawns()
        .into_iter()
        .filter(|spawn| spawn.label == "engine-wineserver-kill")
        .collect()
}

#[tokio::test]
async fn the_plain_branch_stops_the_wineserver_its_own_probe_started_before_the_launch() {
    // RF1, the named cause: the pre-flight's `--demo-status` run boots the game's bottle (a `wineserver`
    // without the launch's sync environment), the plain branch switches nothing, and legendary's wine child
    // then meets that warm server and never starts. The restore branch's switch kills the server first (87-72,
    // `## Root cause`), so the plain branch must do the same before it hands the launch over.
    let (rig, reply) = plain_branch().await;
    assert_eq!(reply["kind"], "use", "reply: {reply}");
    let kills = wineserver_kills(&rig);
    assert_eq!(
        kills.len(),
        1,
        "one wineserver kill for the game's bottle on the plain branch: {:?}",
        rig.runner.spawns()
    );
    let bin_dir = rig.profile.root().join(BIN_REL);
    assert_eq!(
        kills[0].program,
        bin_dir.join("wineserver").to_string_lossy().as_ref(),
        "the kill runs CrossOver's own wineserver"
    );
    assert_eq!(kills[0].argv, ["-k"]);
    assert_eq!(
        kills[0].env_set.get("WINEPREFIX").map(String::as_str),
        Some(
            rig.profile
                .bottles_root()
                .join(&rig.bottle)
                .to_string_lossy()
                .as_ref()
        ),
        "the kill is aimed at the game's own bottle directory"
    );
    // After the probe that started the server, never before it.
    let order: Vec<&str> = rig
        .runner
        .spawns()
        .iter()
        .map(|spawn| spawn.label)
        .collect();
    let probe_at = order.iter().position(|label| label.contains("demo-status"));
    let kill_at = order
        .iter()
        .position(|label| *label == "engine-wineserver-kill");
    assert!(
        probe_at.is_some() && probe_at < kill_at,
        "the kill comes after the demo-status probe: {order:?}"
    );
}

#[tokio::test]
async fn the_plain_branch_leaves_the_bottles_wineserver_alone_while_another_game_runs_in_it() {
    // A second game of the bottle keeps its server (59-REVIEW WR-07: never stop a server under a running game).
    let rig = rig("fx-crossover-marker");
    assert!(rig
        .ctx
        .ledger
        .mark_game_running(None, &rig.bottle, "legendary:other-game"));
    let reply = dispatch("engine_launch_select", &[request(&rig)], &rig.ctx)
        .await
        .expect("the step answers");
    assert_eq!(reply["kind"], "use", "reply: {reply}");
    assert!(
        wineserver_kills(&rig).is_empty(),
        "no kill with another game running in the bottle: {:?}",
        rig.runner.spawns()
    );
}

#[tokio::test]
async fn the_plain_branch_leaves_the_wineserver_alone_while_the_same_game_still_runs() {
    // A second Play on a game that is still marked running must not stop the server under it.
    let rig = rig("fx-crossover-marker");
    let key = format!("{RUNNER}:{APP}");
    assert!(rig.ctx.ledger.mark_game_running(None, &rig.bottle, &key));
    let reply = dispatch("engine_launch_select", &[request(&rig)], &rig.ctx)
        .await
        .expect("the step answers");
    assert_eq!(reply["kind"], "use", "reply: {reply}");
    assert!(
        wineserver_kills(&rig).is_empty(),
        "no kill while the game itself is marked running: {:?}",
        rig.runner.spawns()
    );
}

#[tokio::test]
async fn the_restore_branch_does_not_add_a_second_kill_after_its_switch() {
    // The real switch stops the previous engine's server itself (scripted here); the step adds nothing.
    let (rig, _reply, handed) = restore_branch().await;
    assert_eq!(handed.len(), 1, "the switch ran once: {handed:?}");
    assert!(
        wineserver_kills(&rig).is_empty(),
        "the step does not kill after a switch that ran: {:?}",
        rig.runner.spawns()
    );
}

// ---------------------------------------------------------------------------------------------------------
// The twin for an AUTOMATIC fallback to the built-in engine (debug `rust-nonsteam-fallback-relaunch`).
//
// The pre-flight probe runs for every Automatic or CrossOver title and boots the bottle's CrossOver wineserver;
// when it says Expired or Broken the launch runs on the built-in engine in that same bottle directory, and a
// Wine-Staging client that meets the CrossOver server exits at once. Nothing stopped it on a relaunch: the
// marker is already on the pin, so the switch is a no-op, and the RF1 stop covered a healthy CrossOver only.
// ---------------------------------------------------------------------------------------------------------

/// What the probe prints for an expired CrossOver (`parse_demo_status`'s `Expired`).
const EXPIRED: &str = "Demo version (expired 3 days ago)\n";
/// What it prints when it answers but nothing the parser knows: `Broken`, not inconclusive, no retry.
const UNRECOGNISED: &str = "something else entirely\n";

/// A fallback rig: the bottle's marker already on the current pin (a relaunch), that pin installed, and the
/// probe saying `probe`.
fn fallback_rig(probe: &'static str) -> Rig {
    rig_with(&Setup {
        probe,
        pin_installed: true,
        ..Setup::new("fx-pinned-current")
    })
}

/// The probe spawns a case recorded.
fn probes(rig: &Rig) -> Vec<gamelib_engine::testing::RecordedSpawn> {
    rig.runner
        .spawns()
        .into_iter()
        .filter(|spawn| spawn.label == "engine-demo-status")
        .collect()
}

/// What the step handed back for a fallback launch: the built-in engine, for `reason`, in the game's bottle.
fn assert_fallback_reply(reply: &Value, reason: &str) {
    assert_eq!(reply["kind"], "use", "reply: {reply}");
    assert_eq!(
        reply["selection"]["kind"], "pinned",
        "selection: {}",
        reply["selection"]
    );
    assert_eq!(
        reply["selection"]["reason"], reason,
        "selection: {}",
        reply["selection"]
    );
}

#[tokio::test]
async fn a_fallback_launch_runs_in_the_bottle_the_probe_named() {
    // The open question of the todo, settled at the desk: the probe's `CX_BOTTLE` and the fallback launch's
    // `winePrefix` are the one bottle directory, so the probe's CrossOver wineserver is in the client's prefix.
    let rig = fallback_rig(EXPIRED);
    let reply = dispatch("engine_launch_select", &[request(&rig)], &rig.ctx)
        .await
        .expect("the step answers");
    assert_fallback_reply(&reply, "cx-expired");
    let probes = probes(&rig);
    assert_eq!(probes.len(), 1, "one probe: {:?}", rig.runner.spawns());
    assert_eq!(
        probes[0].env_set.get("CX_BOTTLE").map(String::as_str),
        Some(rig.bottle.as_str()),
        "the probe names the game's own bottle"
    );
    let bottle_dir = rig
        .profile
        .bottles_root()
        .join(&rig.bottle)
        .to_string_lossy()
        .into_owned();
    assert_eq!(
        reply["launchSettings"]["winePrefix"], bottle_dir,
        "the fallback client's prefix is that bottle's directory"
    );
    assert_eq!(reply["launchSettings"]["wineCrossoverBottle"], rig.bottle);
}

#[tokio::test]
async fn a_fallback_relaunch_stops_the_wineserver_its_own_probe_started_before_the_launch() {
    // The marker is already on the pin (launch 2 and later): the switch is a no-op, so the probe's CrossOver
    // server would still be up when the Staging client spawns in the same prefix.
    let rig = fallback_rig(EXPIRED);
    let reply = dispatch("engine_launch_select", &[request(&rig)], &rig.ctx)
        .await
        .expect("the step answers");
    assert_fallback_reply(&reply, "cx-expired");
    let kills = wineserver_kills(&rig);
    assert_eq!(
        kills.len(),
        1,
        "one stock wineserver kill for the game's bottle on a fallback relaunch: {:?}",
        rig.runner.spawns()
    );
    let bin_dir = rig.profile.root().join(BIN_REL);
    assert_eq!(
        kills[0].program,
        bin_dir.join("wineserver").to_string_lossy().as_ref(),
        "the kill runs CrossOver's own wineserver, the one the probe started"
    );
    assert_eq!(kills[0].argv, ["-k"]);
    assert_eq!(
        kills[0].env_set.get("WINEPREFIX").map(String::as_str),
        Some(
            rig.profile
                .bottles_root()
                .join(&rig.bottle)
                .to_string_lossy()
                .as_ref()
        ),
        "the kill is aimed at the game's own bottle directory"
    );
    assert_eq!(
        kills[0].env_set.get("CX_ROOT").map(String::as_str),
        Some(
            rig.profile
                .root()
                .join("Applications/CrossOver.app/Contents/SharedSupport/CrossOver")
                .to_string_lossy()
                .as_ref()
        ),
        "CrossOver's wineserver is given its root, as the RF1 stop and the switch's kill give it"
    );
    let order: Vec<&str> = rig
        .runner
        .spawns()
        .iter()
        .map(|spawn| spawn.label)
        .collect();
    let probe_at = order
        .iter()
        .position(|label| *label == "engine-demo-status");
    let kill_at = order
        .iter()
        .position(|label| *label == "engine-wineserver-kill");
    assert!(
        probe_at.is_some() && probe_at < kill_at,
        "the kill comes after the demo-status probe that started the server: {order:?}"
    );
    assert!(
        rig.runner.unscripted().is_empty(),
        "no spawn the case did not script: {:?}",
        rig.runner.unscripted()
    );
}

#[tokio::test]
async fn a_fallback_whose_probe_found_crossover_broken_stops_the_probes_wineserver_too() {
    // `cx-broken` (the probe answered, nothing the parser knows) leaves the same server up as `cx-expired`.
    let rig = fallback_rig(UNRECOGNISED);
    let reply = dispatch("engine_launch_select", &[request(&rig)], &rig.ctx)
        .await
        .expect("the step answers");
    assert_fallback_reply(&reply, "cx-broken");
    assert_eq!(
        wineserver_kills(&rig).len(),
        1,
        "one stock wineserver kill: {:?}",
        rig.runner.spawns()
    );
}

#[tokio::test]
async fn a_fallback_stops_the_probes_wineserver_whether_or_not_the_switch_says_it_switched() {
    // `switched` is not a promise that the probe's server is gone: the switch's DXVK-retry path (the last
    // switch into this engine left DXVK uninstalled) answers `switched` with no kill at all. Here the switch is
    // scripted to answer `switched` and kill nothing, so the stop is the step's own.
    let rig = fallback_rig(EXPIRED);
    let deps = ScriptedSwitch {
        real: CtxStepDeps,
        handed: Mutex::new(Vec::new()),
    };
    let reply = select_engine_for_launch(&rig.ctx, &deps, &select_args(&rig)).await;
    assert_eq!(reply.kind, SelectKind::Use, "reply: {reply:?}");
    assert_eq!(
        deps.handed.lock().unwrap_or_else(|e| e.into_inner()).len(),
        1,
        "the switch ran once"
    );
    assert_eq!(
        wineserver_kills(&rig).len(),
        1,
        "one stock wineserver kill after a switch that kills nothing itself: {:?}",
        rig.runner.spawns()
    );
}

#[tokio::test]
async fn a_fallback_leaves_the_bottles_wineserver_alone_while_another_game_runs_in_it() {
    // 59-REVIEW WR-07 again: never stop a server under a running game, whatever the engine.
    let rig = fallback_rig(EXPIRED);
    assert!(rig
        .ctx
        .ledger
        .mark_game_running(None, &rig.bottle, "legendary:other-game"));
    let reply = dispatch("engine_launch_select", &[request(&rig)], &rig.ctx)
        .await
        .expect("the step answers");
    assert_fallback_reply(&reply, "cx-expired");
    assert!(
        wineserver_kills(&rig).is_empty(),
        "no kill with another game running in the bottle: {:?}",
        rig.runner.spawns()
    );
}

#[tokio::test]
async fn an_engine_override_to_the_built_in_engine_runs_no_probe_and_stops_nothing() {
    // `decide_launch_engine` returns before any probe for a `pinned:` override, so no CrossOver server exists:
    // a stop would only cost a CrossOver lookup per launch.
    let rig = rig_with(&Setup {
        override_id: "pinned:wine-staging-11.20",
        pin_installed: true,
        ..Setup::new("fx-pinned-current")
    });
    let reply = dispatch("engine_launch_select", &[request(&rig)], &rig.ctx)
        .await
        .expect("the step answers");
    assert_fallback_reply(&reply, "override");
    assert!(
        probes(&rig).is_empty(),
        "an override is never pre-flighted: {:?}",
        rig.runner.spawns()
    );
    assert!(
        wineserver_kills(&rig).is_empty(),
        "no kill for an override: {:?}",
        rig.runner.spawns()
    );
}

#[tokio::test]
async fn a_fallback_with_no_crossover_installed_stops_nothing() {
    // `cx-missing`: there is no CrossOver to probe and no CrossOver wineserver to ask to stop.
    let rig = rig_with(&Setup {
        crossover: false,
        pin_installed: true,
        ..Setup::new("fx-pinned-current")
    });
    let reply = dispatch("engine_launch_select", &[request(&rig)], &rig.ctx)
        .await
        .expect("the step answers");
    assert_fallback_reply(&reply, "cx-missing");
    assert!(
        probes(&rig).is_empty(),
        "no CrossOver, no probe: {:?}",
        rig.runner.spawns()
    );
    assert!(
        wineserver_kills(&rig).is_empty(),
        "no kill without a CrossOver: {:?}",
        rig.runner.spawns()
    );
}
