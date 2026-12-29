//! The `direct_launch` golden family (90.2-03) replayed through `gamelib_steamlaunch::direct` and
//! `gamelib_steamlaunch::macho` (90.2-12).
//!
//! Every case runs in a fresh fake HOME (`tests/common`): the `seed.files` are written there, and so is
//! the oracle's install world (`seed.bridge`): each `binaries` entry from its recorded bytes (`hex`), each
//! `dirs` entry as an empty folder and `fill` as `count` empty files (`f00000`, ...) in one folder. The
//! Mach-O probes then read real files through [`Files`](gamelib_steamlaunch::ports::Files). Each step's
//! `rust` entries (the ACF read, the notice seq) are answered in order, its `spawns` are asserted (argv,
//! class `game`, no bound) and `emits` and `bus` are compared, and so is its `result`.
//!
//! How the oracle's (`steamLaunchDirect.oracle.test.ts`) hand-offs map onto the Rust:
//!
//! - **`anon-pics`.** The anonymous client's `get('launch-target')` and `getProductInfo([appId], [], true)`
//!   are one [`LaunchPics::launch_product_info`] here (steamcm connects on demand). The replay's port
//!   records both terminals for a read the Rust made, the first alone when the seed has no anonymous
//!   client (`no-client`), and answers the seeded reply (`no-entry`, `public-only`, `rejects`, an
//!   `appinfo`).
//! - **`bridge-verdict`.** Since 97.3-08 a bridge install's verdict is computed in Rust and answered, never
//!   handed back. The replay's [`BridgeVerdicts`] port records the input the Rust computed it from as the
//!   terminal and answers the TS bridge arm's recorded verdict (`seed.bridge.bridgeVerdict`); the verdict's own
//!   probes are `golden_direct_bridge_verdict.rs`'s.
//! - **`bridge-launch` / `steam-launch`.** [`DirectLaunchOutcome::Bridge`] is the Play's to act on (it runs the
//!   bridge head) and [`DirectLaunchOutcome::ViaSteam`] the normal Steam launch; the replay plays what the TS
//!   did with them (`seed.bridge.bridgeLaunch`, the normal Steam launch answering `true`).
//! - **`run`.** The TS `runner.run` options are the replay's [`DirectGames`] record: `cwd` and `track` as
//!   the Rust asked for them, and `timeout: {none}` and `resolveOn: 'exit'`, which [`DirectGames::start`]
//!   always means (no bound, a leader exit). A run is recorded before it is spawned, so a failed spawn
//!   still holds one, as the TS recorded it.
//! - **`exit`.** The recorded exit (`{afterMs, result: {code, killedByUs}}`) ends the run the launch
//!   started, at `afterMs` on the step's clock.
//! - **`cached`.** The `steam_direct_launch_verdict` record after the step (the recorded `files.created`
//!   names the same store file).
#![cfg_attr(not(unix), allow(dead_code, unused_imports))]

mod common;

use std::fs;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, MutexGuard};

use common::{
    build_ctx, golden_root, load_family_in, report, FakeHome, GoldenCase, GoldenStep, Scripted,
};
use gamelib_steamlaunch::direct::{
    self, BridgeInstall, BridgeVerdicts, DirectExit, DirectGames, DirectHost, DirectLaunchKind,
    DirectLaunchOutcome, DirectLaunchVerdict, DirectRun, FollowHost, KnownFixDrm, LaunchPics,
    LaunchPlan, NoticeSeq, OnDirectExit, Reason, SteamBottle, Verdict, Warning,
};
use gamelib_steamlaunch::launch_miss::LaunchMisses;
use gamelib_steamlaunch::ports::{GameSpawn, GameStarted, LaunchCtx, LaunchStoreName, ProcSpawn};
use gamelib_steamlaunch::procscan::ProcFacts;
use gamelib_steamlaunch::stop::STEAM_DIRECT_TRACK_RUNNER;
use gamelib_steamlaunch::stop::{SteamLibraries, StopHost, TrackedRuns};
use gamelib_steamlaunch::watch::{PollRunningClaims, WatchHost, WatchOptions, WatchRegistry};
use serde_json::{json, Value};

/// The appId every recorded case is about.
const APP: &str = "900500";

fn locked<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|e| e.into_inner())
}

/// The oracle's world around the ports, shared by the narrow ports below.
struct World {
    scripted: Arc<Scripted>,
    local_fixes: PathBuf,
    terminals: Mutex<Vec<Value>>,
    runs: Mutex<Vec<Value>>,
    exits: Mutex<Vec<OnDirectExit>>,
}

impl World {
    fn terminal(&self, name: &str, args: Value) {
        locked(&self.terminals).push(json!({ "name": name, "args": args }));
    }
}

/// The recorded TS bridge verdict as a [`Verdict`] (`seed.bridge.bridgeVerdict`).
fn recorded_verdict(recorded: &Value) -> Verdict {
    if recorded["applies"] != json!(true) {
        let reason = [
            Reason::HostUnsupported,
            Reason::RouteUnsupported,
            Reason::NotInstalled,
            Reason::SteamDrm,
            Reason::MacArchUnsupported,
        ]
        .into_iter()
        .find(|r| json!(r.as_str()) == recorded["reason"])
        .unwrap_or_else(|| panic!("unscripted bridge reason {}", recorded["reason"]));
        return Verdict::No(reason);
    }
    let warning = [Warning::None, Warning::SteamApi, Warning::Unknown]
        .into_iter()
        .find(|w| json!(w.as_str()) == recorded["warning"])
        .unwrap_or_else(|| panic!("unscripted bridge warning {}", recorded["warning"]));
    Verdict::Applies {
        kind: DirectLaunchKind::Bridge,
        warning,
        launch: LaunchPlan {
            binary_path: None,
            args: recorded["launch"]["args"]
                .as_array()
                .map(|args| {
                    args.iter()
                        .filter_map(|a| a.as_str().map(str::to_string))
                        .collect()
                })
                .unwrap_or_default(),
            working_dir: None,
        },
    }
}

/// The bridge verdict port: records the input the Rust computed the verdict from, answers the recorded one.
struct ScriptedBridge(Arc<World>);

impl BridgeVerdicts for ScriptedBridge {
    fn verdict(&self, _ctx: &LaunchCtx, handoff: &BridgeInstall) -> Verdict {
        let world = &self.0;
        world.terminal("bridge-verdict", handoff.to_json());
        recorded_verdict(&world.scripted.bridge()["bridgeVerdict"])
    }
}

struct Pics(Arc<World>);

impl LaunchPics for Pics {
    fn launch_product_info(&self, app_id: u32) -> Result<Option<Value>, String> {
        let world = &self.0;
        world.terminal(
            "anon-pics",
            json!({ "op": "get", "reason": "launch-target" }),
        );
        let pics = world.scripted.bridge().get("pics").cloned();
        let pics = pics.unwrap_or_else(|| json!("no-entry"));
        if pics == json!("no-client") {
            return Ok(None);
        }
        world.terminal(
            "anon-pics",
            json!({ "op": "getProductInfo", "apps": [app_id], "packages": [], "tokens": true }),
        );
        match pics.as_str() {
            Some("rejects") => Err("oracle: PICS unreachable".to_string()),
            Some("no-entry") => Ok(Some(json!({ "apps": {} }))),
            Some("public-only") => Ok(Some(
                json!({ "apps": { app_id.to_string(): { "appinfo": { "public_only": "1" } } } }),
            )),
            _ => Ok(Some(
                json!({ "apps": { app_id.to_string(): { "appinfo": pics["appinfo"] } } }),
            )),
        }
    }
}

/// The local known-fix layer the oracle seeded (`<localFixes>/<appId>-steam.json`).
struct LocalFixes(Arc<World>);

impl KnownFixDrm for LocalFixes {
    fn drm(&self, app_id: &str) -> Result<Option<Value>, String> {
        let path = self.0.local_fixes.join(format!("{app_id}-steam.json"));
        let Ok(text) = fs::read_to_string(path) else {
            return Ok(None);
        };
        let fix: Value = serde_json::from_str(&text).map_err(|e| e.to_string())?;
        Ok(fix.get("drm").cloned())
    }
}

/// The oracle stores no `wineCrossoverBottle`: the default bottle.
struct NoStoredBottle;

impl SteamBottle for NoStoredBottle {
    fn stored_name(&self) -> Option<String> {
        None
    }
}

/// The ports a follow reads beyond the scripted ones, none of which the recorded cases touch: the follow
/// is given its install folder, so no library or process fact is read (G-90.2-4-WATCH).
struct NoFollowFacts;

impl SteamLibraries for NoFollowFacts {
    fn steam_libraries(&self) -> Result<Vec<String>, String> {
        Err("direct_launch golden: the follow reads no library".to_string())
    }
}

impl ProcFacts for NoFollowFacts {
    fn read_exe(&self, _pid: u32) -> Option<String> {
        None
    }
    fn realpath(&self, path: &str) -> String {
        path.to_string()
    }
    fn system_root(&self) -> Option<String> {
        None
    }
}

impl TrackedRuns for NoFollowFacts {
    fn kill_tracked(&self, _runner: &str, _key: &str) -> Result<usize, String> {
        Ok(0)
    }
}

/// The follow the replay runs after a leader exit: one look of the early window (poll and window both
/// 2 s), so a recorded exit that is followed scripts one poller read and one scan answering "no
/// successor" (the amendments of G-90.2-4-WATCH).
impl LaunchMisses for NoFollowFacts {
    fn missed(&self, _ctx: &LaunchCtx, _app_id: &str) {}
}

fn follow_host() -> FollowHost {
    FollowHost {
        watch: WatchHost {
            stop: StopHost {
                libraries: Arc::new(NoFollowFacts),
                procs: Arc::new(NoFollowFacts),
                tracked: Arc::new(NoFollowFacts),
                watches: Arc::new(WatchRegistry::new()),
            },
            claims: Arc::new(PollRunningClaims),
            misses: Arc::new(NoFollowFacts),
        },
        options: WatchOptions {
            poll: std::time::Duration::from_millis(2_000),
            start_window: std::time::Duration::from_millis(2_000),
            ..WatchOptions::default()
        },
    }
}

/// The tracked run over the scripted [`ProcSpawn::spawn_game`], recording the TS run options.
struct Games(Arc<World>);

impl DirectGames for Games {
    fn start(
        &self,
        ctx: &LaunchCtx,
        run: DirectRun,
        on_exit: OnDirectExit,
    ) -> Result<GameStarted, String> {
        let world = &self.0;
        locked(&world.runs).push(json!({
            "cwd": run.cwd.to_string_lossy(),
            "track": { "runner": STEAM_DIRECT_TRACK_RUNNER, "key": run.app_id },
            "timeout": { "none": true, "reason": "a game session lasts as long as the player keeps it open" },
            "resolveOn": "exit",
        }));
        let game = GameSpawn {
            argv: run.argv,
            cwd: Some(run.cwd),
            env: Vec::new(),
            capture: ctx
                .paths
                .app_folder
                .join("launches")
                .join("steam-direct.out"),
        };
        let started = world.scripted.spawn_game(game, Box::new(|_| {}))?;
        locked(&world.exits).push(on_exit);
        Ok(started)
    }
}

/// Writes the oracle's install world into the fake HOME.
fn materialise(case: &GoldenCase, home: &FakeHome) {
    let bridge = &case.seed.bridge;
    let at = |rel: &str| {
        rel.split('/')
            .fold(home.path().to_path_buf(), |path, part| path.join(part))
    };
    if let Some(binaries) = bridge.get("binaries").and_then(Value::as_object) {
        for (rel, bin) in binaries {
            let hex = bin["hex"].as_str().expect("a binary's hex");
            let bytes: Vec<u8> = (0..hex.len())
                .step_by(2)
                .map(|i| u8::from_str_radix(&hex[i..i + 2], 16).expect("hex"))
                .collect();
            let path = at(rel);
            fs::create_dir_all(path.parent().expect("a parent")).expect("binary folder");
            fs::write(&path, bytes).expect("write a binary");
        }
    }
    if let Some(dirs) = bridge.get("dirs").and_then(Value::as_array) {
        for dir in dirs {
            fs::create_dir_all(at(dir.as_str().expect("a dir"))).expect("create a dir");
        }
    }
    if let Some(fill) = bridge.get("fill").filter(|f| f.is_object()) {
        let dir = at(fill["dir"].as_str().expect("fill.dir"));
        fs::create_dir_all(&dir).expect("fill folder");
        for i in 0..fill["count"].as_u64().expect("fill.count") {
            fs::write(dir.join(format!("f{i:05}")), b"").expect("fill file");
        }
    }
}

/// A case replayed against a documented difference from the recording (`direct_launch/deltas.json`). The
/// recording stays as the TypeScript wrote it; [`expected_result`] derives what the replay expects from it.
struct Delta {
    id: &'static str,
}

/// 97-06 (D-10(a)): the cases whose recorded hand-off carries the bridge bottle's `steamapps/common` as its
/// `installPath`, where the Rust carries the game's own folder.
const DELTAS: &[Delta] = &[
    Delta {
        id: "dl--bridge-install-handoff",
    },
    Delta {
        id: "dl--launch-bridge-handoff",
    },
];

/// The `installdir` of the case's bridge appmanifest, read from the case's seeded files, never typed.
fn seeded_bridge_installdir(case: &GoldenCase) -> String {
    let (path, text) = case
        .seed
        .files
        .iter()
        .find(|(path, _)| {
            path.contains("/GameLibSteamBridge-")
                && path.ends_with(&format!("appmanifest_{APP}.acf"))
        })
        .unwrap_or_else(|| panic!("{}: no seeded bridge appmanifest", case.case));
    gamelib_steamfiles::acf::read_acf_bytes(text.as_bytes())
        .record
        .and_then(|record| record.installdir)
        .unwrap_or_else(|| panic!("{}: {path} names no installdir", case.case))
}

/// What the replay expects of a step: the recording, except for a [`DELTAS`] case's hand-off. D-10(a): the
/// recorded `bridge-verdict` terminal's `installPath` is the bridge bottle's `steamapps/common` (asserted),
/// and the Rust's is that folder plus the seeded manifest's `installdir`. Nothing else differs.
fn expected_result(case: &GoldenCase, step: &GoldenStep) -> Value {
    let mut want = step.result.clone();
    if !DELTAS.iter().any(|delta| delta.id == case.case) {
        return want;
    }
    let installdir = seeded_bridge_installdir(case);
    let Some(terminals) = want["terminals"].as_array_mut() else {
        return want;
    };
    for terminal in terminals
        .iter_mut()
        .filter(|t| t["name"] == json!("bridge-verdict"))
    {
        let recorded = terminal["args"]["installPath"]
            .as_str()
            .unwrap_or_else(|| panic!("{}: the recorded hand-off has no installPath", case.case))
            .to_string();
        assert!(
            recorded.ends_with("/steamapps/common"),
            "{}: the recorded installPath is not a steamapps/common ({recorded})",
            case.case
        );
        terminal["args"]["installPath"] = json!(format!("{recorded}/{installdir}"));
    }
    want
}

/// `toView` of a recorded TS verdict.
fn view_of(verdict: &Value) -> Value {
    if verdict["applies"] == json!(true) {
        json!({ "applies": true, "kind": verdict["kind"], "warning": verdict["warning"] })
    } else {
        json!({ "applies": false, "reason": verdict["reason"] })
    }
}

/// What the Play does with a bridge launch (97.3-08: the head runs in process; the replay plays the recorded
/// `launchBridgeGame`): the `bridge-launch` terminal with the verdict's arguments, then the normal Steam launch
/// when the head reported a late Steam DRM.
fn play_bridge_launch(world: &World, args: &[String]) -> bool {
    let bridge = world.scripted.bridge();
    world.terminal(
        "bridge-launch",
        json!({ "appId": APP, "withoutSteam": { "args": args } }),
    );
    let launched = bridge["bridgeLaunch"]["launched"] == json!(true);
    if !launched && bridge["bridgeLaunch"]["needsSteam"] == json!(true) {
        world.terminal("steam-launch", json!({ "appId": APP }));
        return true;
    }
    launched
}

fn replay(case: &GoldenCase) -> Vec<String> {
    let home = FakeHome::for_case(case);
    materialise(case, &home);
    let scripted = Scripted::new(case, &home);
    let ctx = build_ctx(case, &scripted, &home);
    let world = Arc::new(World {
        scripted: scripted.clone(),
        local_fixes: ctx.paths.local_fixes.clone(),
        terminals: Mutex::new(Vec::new()),
        runs: Mutex::new(Vec::new()),
        exits: Mutex::new(Vec::new()),
    });
    let follow = follow_host();
    let watches = Arc::clone(&follow.watch.stop.watches);
    let host = Arc::new(DirectHost {
        pics: Arc::new(Pics(world.clone())),
        known_fix: Arc::new(LocalFixes(world.clone())),
        steam_bottle: Arc::new(NoStoredBottle),
        games: Arc::new(Games(world.clone())),
        notice_seq: Arc::new(NoticeSeq::new()),
        follow: Some(follow),
        bridge: Some(Arc::new(ScriptedBridge(world.clone()))),
        scripts: Arc::new(gamelib_steambridge::session::ports::NoGameScripts),
        pe_scans: Arc::new(gamelib_steambridge::prod::InProcessScans),
        libraries: Arc::new(NoFollowFacts),
    });

    let mut problems = Vec::new();
    for (i, step) in case.steps.iter().enumerate() {
        let at = format!("{} step {i} ({})", case.case, step.op);
        scripted.begin(step);
        locked(&world.terminals).clear();
        locked(&world.runs).clear();
        let app_id = step.input["appId"].as_str().unwrap_or(APP);
        let mut result = match step.op.as_str() {
            "verdict" => {
                let DirectLaunchVerdict::Answered(answered) =
                    direct::direct_launch_verdict(&ctx, &host, app_id);
                let verdict = answered.to_json();
                json!({ "verdict": verdict, "view": view_of(&verdict) })
            }
            "launch" => {
                let answer = match direct::launch_without_steam(&ctx, &host, app_id) {
                    DirectLaunchOutcome::Started => true,
                    DirectLaunchOutcome::NotStarted => false,
                    DirectLaunchOutcome::ViaSteam { .. } => {
                        world.terminal("steam-launch", json!({ "appId": app_id }));
                        true
                    }
                    DirectLaunchOutcome::Bridge { args } => play_bridge_launch(&world, &args),
                };
                let run = Value::Array(locked(&world.runs).drain(..).collect());
                json!({ "answer": answer, "run": run })
            }
            "exit" => {
                let exit = &step.input["result"];
                let on_exit = {
                    let mut exits = locked(&world.exits);
                    (!exits.is_empty()).then(|| exits.remove(0))
                };
                match on_exit {
                    Some(on_exit) => on_exit(DirectExit {
                        code: exit["code"].as_i64().map(|c| c as i32),
                        killed_by_us: exit["killedByUs"] == json!(true),
                    }),
                    None => problems.push(format!("{at}: no started run to end")),
                }
                // A followed exit ends on the follow's own thread: wait until it has left the registry,
                // which it does after its last port call.
                let waited = std::time::Instant::now();
                while watches.get(APP).is_some() {
                    if waited.elapsed() > std::time::Duration::from_secs(10) {
                        problems.push(format!("{at}: the follow never ended"));
                        break;
                    }
                    std::thread::sleep(std::time::Duration::from_millis(2));
                }
                json!({})
            }
            other => {
                problems.push(format!("{at}: unknown op {other}"));
                continue;
            }
        };
        result["terminals"] = Value::Array(locked(&world.terminals).drain(..).collect());
        if step.op == "verdict" {
            result["cached"] = scripted
                .store(LaunchStoreName::DirectLaunchVerdict)
                .get(app_id)
                .cloned()
                .unwrap_or(Value::Null);
        }
        let got = home.normalise(&result);
        let want = expected_result(case, step);
        if got != want {
            problems.push(format!(
                "{at}: result recorded {want}, the Rust answered {got}"
            ));
        }
        if let Err(lines) = scripted.finish() {
            problems.extend(lines.into_iter().map(|l| format!("{at}: {l}")));
        }
    }
    problems
}

/// `direct_launch/deltas.json` names exactly the cases [`DELTAS`] replays differently (the 97-06 entries; the
/// 90.2 entries before them describe amended recordings), each with a reason that names D-10(a), the plan
/// and that the recording is not re-recorded, and every one is a recorded case.
#[test]
fn the_documented_bridge_hand_off_deltas_are_exactly_those_this_replay_treats_differently() {
    let path = golden_root().join("direct_launch").join("deltas.json");
    let text = fs::read_to_string(&path).expect("direct_launch/deltas.json exists");
    let deltas: Value = serde_json::from_str(&text).expect("deltas.json is JSON");
    let deltas = deltas.as_object().expect("deltas.json is an object");
    let mut keys: Vec<&str> = deltas
        .iter()
        .filter(|(_, why)| why.as_str().is_some_and(|why| why.contains("97-06")))
        .map(|(id, _)| id.as_str())
        .collect();
    keys.sort_unstable();
    let mut wanted: Vec<&str> = DELTAS.iter().map(|delta| delta.id).collect();
    wanted.sort_unstable();
    assert_eq!(keys, wanted, "deltas.json names the replay's delta cases");
    let (cases, _) = load_family_in(&golden_root(), "direct_launch");
    for delta in DELTAS {
        let why = deltas[delta.id].as_str().unwrap_or_default();
        assert!(
            why.contains("D-10(a)"),
            "{}: the reason names no D-10(a)",
            delta.id
        );
        assert!(
            why.contains("97.3-08"),
            "{}: the reason names no 97.3-08",
            delta.id
        );
        assert!(
            why.contains("installPath"),
            "{}: the reason names no installPath",
            delta.id
        );
        assert!(
            cases.iter().any(|c| c.case == delta.id),
            "{}: no recorded direct_launch case has this id",
            delta.id
        );
    }
}

/// D-10(a): a bridge title whose manifest names no usable `installdir` has no game folder, so it is
/// `not-installed` (never `steamapps/common` itself, which is what the TypeScript's hand-off named). A name
/// that is not one plain folder (`..`, a separator) is refused the same way.
#[test]
fn a_bridge_manifest_without_a_usable_installdir_is_not_installed() {
    let (cases, _) = load_family_in(&golden_root(), "direct_launch");
    let recorded = cases
        .iter()
        .find(|c| c.case == "dl--bridge-install-handoff")
        .expect("the bridge hand-off case");
    let acf = recorded
        .seed
        .files
        .keys()
        .find(|path| {
            path.ends_with(&format!("appmanifest_{APP}.acf"))
                && path.contains("GameLibSteamBridge-")
        })
        .expect("the seeded bridge manifest")
        .clone();
    for (name, manifest) in [
        (
            "none",
            "\"AppState\"\n{\n\t\"appid\"\t\t\"900500\"\n}\n".to_string(),
        ),
        (
            "blank",
            "\"AppState\"\n{\n\t\"installdir\"\t\t\" \"\n}\n".to_string(),
        ),
        (
            "traversal",
            "\"AppState\"\n{\n\t\"installdir\"\t\t\"..\"\n}\n".to_string(),
        ),
        (
            "separator",
            "\"AppState\"\n{\n\t\"installdir\"\t\t\"a/b\"\n}\n".to_string(),
        ),
        ("not a manifest", "not a manifest".to_string()),
    ] {
        let mut case = recorded.clone();
        case.seed.files.insert(acf.clone(), manifest);
        let home = FakeHome::for_case(&case);
        let scripted = Scripted::new(&case, &home);
        let ctx = build_ctx(&case, &scripted, &home);
        let world = Arc::new(World {
            scripted: scripted.clone(),
            local_fixes: ctx.paths.local_fixes.clone(),
            terminals: Mutex::new(Vec::new()),
            runs: Mutex::new(Vec::new()),
            exits: Mutex::new(Vec::new()),
        });
        let host = DirectHost {
            pics: Arc::new(Pics(world.clone())),
            known_fix: Arc::new(LocalFixes(world.clone())),
            steam_bottle: Arc::new(NoStoredBottle),
            games: Arc::new(Games(world)),
            notice_seq: Arc::new(NoticeSeq::new()),
            follow: None,
            bridge: None,
            scripts: Arc::new(gamelib_steambridge::session::ports::NoGameScripts),
            pe_scans: Arc::new(gamelib_steambridge::prod::InProcessScans),
            libraries: Arc::new(NoFollowFacts),
        };
        scripted.begin(&case.steps[0]);
        let verdict = direct::direct_launch_verdict(&ctx, &host, APP);
        assert_eq!(
            verdict,
            DirectLaunchVerdict::Answered(direct::Verdict::No(direct::Reason::NotInstalled)),
            "{name}: a bridge manifest with no usable installdir"
        );
    }
}

fn one(case_id: &str) {
    let (cases, _) = load_family_in(&golden_root(), "direct_launch");
    let case = cases
        .iter()
        .find(|c| c.case == case_id)
        .unwrap_or_else(|| panic!("no direct_launch case {case_id}"));
    let problems = replay(case);
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}

/// The tracer: an arm64 thin binary that loads only libSystem applies with no warning, and the verdict
/// is cached under the ACF buildid.
#[test]
fn mac_native_arm64_clean_applies_and_is_cached() {
    one("dl--arm64-clean-applies-and-is-cached");
}

/// Every recorded case: the verdicts, the cache, the launch and the early-exit report.
// POSIX only (90.2-38, CI): the cases launch a Mac native binary at POSIX paths, and `launch_mac_native_without_steam`
// over a Windows host spells them with `\`, so the follow's `ps` scan the recording holds never runs there.
#[cfg(unix)]
#[test]
fn every_direct_launch_case_does_what_the_typescript_did() {
    let (cases, manifest) = load_family_in(&golden_root(), "direct_launch");
    let only = std::env::var("GOLDEN_CASE").ok();
    let mut problems = Vec::new();
    let mut compared = 0;
    for case in &cases {
        if only.as_deref().is_some_and(|c| c != case.case) {
            continue;
        }
        problems.extend(replay(case));
        compared += 1;
    }
    assert!(problems.is_empty(), "{}", problems.join("\n"));
    if only.is_none() {
        assert_eq!(compared, manifest.count, "every manifest case ran");
    }
    report("direct_launch", compared, manifest.floor);
}
