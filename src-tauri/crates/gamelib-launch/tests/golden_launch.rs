//! The Rust replays of the prepare-step goldens recorded from the TypeScript:
//!
//! - `golden/prepare_launch` (88.1-02, 582 cases): the whole step a store manager runs before it builds its game
//!   command, through `gamelib_launch::prepare::launch::prepare_launch` over `ScriptedPrepareDeps`;
//! - `golden/prepare_wine` (88.1-03, 391 cases), the begin half (88.1-12), further down: `prepare_wine_begin`, the
//!   part of `prepareWineLaunch` up to the store-setup point.
//!
//! The first replay:
//!
//! What a case compares, after the documented differences below:
//! - the reply (`result.json`): success, failureReason, mangoHudCommand, gameModeBin, gameScopeCommand and
//!   offlineMode;
//! - the per-game log entries (`log.json`) as `{ level, parts }`, in order (D-30 interim: the TS `LogWriter`
//!   writes them, this step only returns them);
//! - the spawns (`spawns.json`): the program, argv, time limit, environment difference, working directory and
//!   result of the gamescope help probe and of the CrossOver bottle query, each with its spawn class from
//!   `golden/classes.json` (D-21: both are Helper spawns through the context's runner);
//! - the requests (`requests.json`): the Epic status GET (served by gamelib-engine's `Replay` over
//!   `recorded/epic_status`, so no case opens a socket) and, in order, the in-process calls that stand for the
//!   TS's `rustInvoke` requests (the anti-cheat lookup and the umu runtime check and download);
//! - the app's own log lines and the notification (`events.json`).
//!
//! Documented differences (each must be used by at least one case, or the replay fails):
//! - `observation-points`: the `online-monitor` and `hook` events are the TS's own observation points (how often
//!   the monitor was asked, the call of the store hook that resolves offline mode); the Rust step reads the
//!   online flag and applies the same rule in process, and the answer they produced is compared through
//!   `result.json`.
//! - `epic-status-log-fixed-text` (`golden/epic_status/deltas.json`): the unreachable warning leaves the transport
//!   code out.
//! - `wine-spawn-failure-line`: the TS command runner logged `Wine command failed to run: Error: spawn ENOENT`
//!   when the CrossOver query could not start; Rust's wine command core answers that failure in its result and
//!   logs nothing, and the bottle folder is `None` either way.
//! - `discord-rpc-dropped` (`golden/prepare_launch/deltas.json`): no case enables Discord presence, and the
//!   reply never carries a client.
//! - `anticheat-empty-list-no-line` (`golden/prepare_launch/deltas.json`, quick 261203-nwz): the 68 recorded
//!   empty-list cases hold `Anticheats: ` with nothing after it, and the replay compares the empty entry Rust
//!   writes in their place.
//! - `disable-umu-setting-ignored` (`golden/prepare_launch/deltas.json`, quick 261227-k0y): a saved `disableUMU`
//!   is not read. The online Linux cases with it on expect the umu runtime check and download after their
//!   recorded calls; the macOS and Windows cases are replayed without the key.
//! - the settings object in the `Game Settings:` entry is compared as JSON, so the order of its keys (the TS
//!   kept merge order, Rust's maps are sorted) is not compared; every key and value is.
//!
//! A count floor lives in this file next to the replay (equal to the MANIFEST's), so editing the JSON alone
//! cannot lower the bar, and an empty case list fails.
//!
//! Unix only: the recorded paths are POSIX and the fake HOME's roots are normalised to placeholders; a non-unix
//! run prints the skip by name (WR-10).

#![cfg_attr(not(unix), allow(dead_code, unused_imports))]

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use gamelib_core::clock::SystemClock;
use gamelib_core::process::{BoxFuture, LineSink, ProcSpec, SpecOutput, SpecRunner};
use gamelib_core::shutdown::Shutdown;
use gamelib_engine::ctx::{EngineCtx, EnginePaths, Platform};
use gamelib_engine::fetch::Replay;
use gamelib_engine::testing::{
    RecordingEmitter, RecordingLog, RecordingUi, ScriptedSpecRunner, UiEvent,
};
use gamelib_info::ctx::{InfoCtx, InfoPaths, Platform as InfoPlatform};
use gamelib_info::http::ReqwestHttp;
use gamelib_knownfix::ctx::KnownFixCtx;
use gamelib_launch::ctx::LaunchCtx;
use gamelib_launch::prepare::deps::testing::ScriptedPrepareDeps;
use gamelib_launch::prepare::launch::{
    prepare_launch, PrepareHost, PrepareLaunchArgs, PrepareLaunchReply,
};
use gamelib_store::host::StoreHost;
use gamelib_testutil::FakeHome;
use gamelib_wine::ctx::WineCtx;
use serde_json::{json, Map, Value};

/// `golden/prepare_launch` holds 582 cases, the MANIFEST floor; a later edit may raise this, never lower it.
const PREPARE_LAUNCH_FLOOR: usize = 582;

/// The delta id of `disableUMU` being ignored (quick 261227-k0y), and the online Linux Proton cases recorded with
/// it on, which now ask for the umu runtime.
const DISABLE_UMU_DELTA: &str = "disable-umu-setting-ignored";
const DISABLE_UMU_DOWNLOAD_CASES: usize = 25;

/// The version the oracle's requests carried in their `User-Agent` (`GameLib/oracle (+...)`).
const ORACLE_VERSION: &str = "oracle";

const GAMESCOPE: &str = "/usr/bin/gamescope";

fn fixtures() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures")
}

fn golden_dir() -> PathBuf {
    fixtures().join("golden/prepare_launch")
}

fn locales_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../public/locales")
}

fn read_json(path: &Path) -> Value {
    serde_json::from_slice(&std::fs::read(path).unwrap_or_else(|e| panic!("{path:?}: {e}")))
        .unwrap_or_else(|e| panic!("{path:?}: {e}"))
}

/// The delta id of `golden/prepare_wine/deltas.json` (quick 261128-a20): the test's own copy of the literal, as
/// the oracle never imports a production constant.
const GALAXY_DUMMY_SKIP_DELTA: &str = "galaxy-dummy-skips-empty-winepath";

/// The one warning Rust writes where the TS wrote the recorded pair of error lines.
const GALAXY_DUMMY_SKIPPED: &str =
    "Skipped the GalaxyCommunication dummy: winepath gave no path for it in the prefix";

/// The start of the recorded `Couldn't get wine path for <Galaxy dummy path>.` error line.
const RECORDED_WINEPATH_LINE: &str = "Couldn't get wine path for ";

/// The start of the recorded `Failed to install GalaxyCommunication dummy into the prefix: Error: ...` line.
const RECORDED_DUMMY_FAILURE: &str =
    "Failed to install GalaxyCommunication dummy into the prefix: ";

/// The recorded `prepare_wine` cases whose Galaxy winepath answered nothing.
const GALAXY_DUMMY_SKIP_CASES: usize = 23;

/// The delta id of `golden/prepare_launch/deltas.json` (quick 261203-nwz): the test's own copy of the literal.
const EMPTY_ANTICHEAT_DELTA: &str = "anticheat-empty-list-no-line";

/// The text of the recorded anticheats entry for an empty list: the label with nothing after it.
const RECORDED_EMPTY_ANTICHEATS: &str = "Anticheats: \n\n";

/// The recorded `prepare_launch` cases whose anti-cheat info holds an empty `anticheats` list.
const EMPTY_ANTICHEAT_CASES: usize = 68;

/// Swaps each recorded `Anticheats: ` entry with nothing after it for the empty entry Rust writes, and answers how
/// many it swapped (quick 261203-nwz). The TS logged `Anticheats: ${info.anticheats}` whenever the list was truthy,
/// and an empty array is truthy, so it wrote `[["Anticheats: \n\n"]]`. Rust writes the Anticheats text only when the
/// list's text is non-empty, and otherwise the `[[""]]` entry a game with no list writes, so the entry count and
/// positions are unchanged.
fn swap_empty_anticheat_entries(log: &mut Value) -> usize {
    let recorded = json!([[RECORDED_EMPTY_ANTICHEATS]]);
    let mut swapped = 0;
    for entry in log.as_array_mut().into_iter().flatten() {
        if entry["level"] == "info" && entry["parts"] == recorded {
            entry["parts"] = json!([[""]]);
            swapped += 1;
        }
    }
    swapped
}

/// Whether `first` and `second` are the recorded pair the `galaxy-dummy-skips-empty-winepath` delta replaces
/// (quick 261128-a20): the TS logged `Couldn't get wine path for <the Galaxy dummy's path>.` and then, because it
/// went on to copy to `''`, the dummy failure line ending `-> ''`. Rust skips the step with one warning.
fn is_galaxy_skip_pair(first: &Value, second: Option<&Value>) -> bool {
    let is_error_log = |entry: &Value| entry["kind"] == "backend-log" && entry["level"] == "error";
    let Some(second) = second else {
        return false;
    };
    if !is_error_log(first) || !is_error_log(second) {
        return false;
    }
    let first_text = first["text"].as_str().unwrap_or_default();
    let second_text = second["text"].as_str().unwrap_or_default();
    first_text.starts_with(&format!(
        "{RECORDED_WINEPATH_LINE}C:\\ProgramData\\GOG.com\\Galaxy\\redists\\GalaxyCommunication.exe."
    )) && second_text.starts_with(RECORDED_DUMMY_FAILURE)
        && second_text.ends_with("-> ''")
}

/// The delta id of `golden/prepare_wine/deltas.json` (quick 261205-0ya): the test's own copy of the literal, as
/// the oracle never imports a production constant.
const GAME_WINE_INVALID_DELTA: &str = "game-wine-invalid-stops-early";

/// The recorded `prepare_wine` cases whose game wine is invalid and default wine valid, sorted (quick 261205-0ya).
/// The TS carried on with the game's own wine there; Rust's begin step stops at the wine check, so the replay
/// derives their expectations (`game_wine_invalid_begin_of`, `seed_tree_of`).
const GAME_WINE_INVALID_CASES: [&str; 23] = [
    "linux-proton-noumu-003",
    "linux-proton-noumu-006",
    "linux-proton-noumu-007",
    "linux-proton-noumu-013",
    "linux-proton-umu-003",
    "linux-proton-umu-006",
    "linux-proton-umu-007",
    "linux-proton-umu-013",
    "linux-wine-003",
    "linux-wine-006",
    "linux-wine-007",
    "linux-wine-013",
    "mac-crossover-003",
    "mac-crossover-005",
    "mac-crossover-009",
    "mac-crossover-010",
    "mac-toolkit-003",
    "mac-toolkit-006",
    "mac-toolkit-008",
    "mac-wine-003",
    "mac-wine-006",
    "mac-wine-008",
    "named-game-wine-invalid-default-valid",
];

/// The delta id of `golden/prepare_wine/deltas.json` (quick 261206-dgv): the test's own copy of the literal, as
/// the oracle never imports a production constant.
const CROSSOVER_BOTTLE_LINE_DELTA: &str = "crossover-bottle-line-names-the-bottle";

/// The recorded `prepare_wine` cases whose app-log line names the stored prefix although the game's wine is
/// CrossOver and `whoami --verbose` reported a bottle folder (quick 261206-dgv).
const CROSSOVER_BOTTLE_LINE_CASES: usize = 42;

/// The line Rust's reply now makes the adapter write for a recorded CrossOver case (quick 261206-dgv), derived
/// from the recording's own `whoami` spawn: `Updated CrossOver bottle "<name>" at <folder>`, with the name from
/// the spawn's `--bottle` argument and the folder from the `WINEPREFIX = "<folder>"` line of its stderr, kept in
/// the recording's placeholder form. `None` unless the begin trace holds a `Created/Updated Wineprefix at ` app
/// line and, before it, such a spawn reporting a non-empty folder.
fn recorded_bottle_line(begin: &Value) -> Option<String> {
    let trace = begin["trace"].as_array()?;
    let line_at = trace.iter().position(|entry| {
        entry["kind"] == "backend-log"
            && entry["text"]
                .as_str()
                .is_some_and(|text| text.starts_with("Created/Updated Wineprefix at "))
    })?;
    trace[..line_at].iter().find_map(|entry| {
        if entry["kind"] != "spawn" {
            return None;
        }
        let argv: Vec<&str> = entry["argv"]
            .as_array()?
            .iter()
            .filter_map(Value::as_str)
            .collect();
        if !argv.contains(&"whoami") {
            return None;
        }
        let name = *argv.get(argv.iter().position(|arg| *arg == "--bottle")? + 1)?;
        let stderr = entry["result"]["stderr"].as_str()?;
        let after = stderr.split_once("WINEPREFIX = \"")?.1;
        let folder = after.split_once("\"\n")?.0;
        if folder.is_empty() {
            return None;
        }
        Some(format!("Updated CrossOver bottle \"{name}\" at {folder}"))
    })
}

/// The cases of `GAME_WINE_INVALID_CASES` whose recorded finish half holds a `galaxy-dummy-skips-empty-winepath`
/// pair: their finish halves are no longer replayed, so the replay swaps that pair in the other 19 of its 23.
const GAME_WINE_INVALID_GALAXY_CASES: [&str; 4] = [
    "linux-proton-noumu-007",
    "linux-proton-umu-007",
    "linux-wine-007",
    "mac-crossover-005",
];

/// The recorded `prepare_wine` cases where neither wine is valid: the early exit the derived cases now match.
const BOTH_WINES_INVALID_CASES: usize = 25;

/// Whether a recorded begin half is a game-wine-invalid case (quick 261205-0ya): its trace opens with the
/// engine's launch settings, then the game wine's validity answered false, then the default wine's answered true.
fn is_game_wine_invalid_case(begin: &Value) -> bool {
    let Some(trace) = begin["trace"].as_array() else {
        return false;
    };
    let request = |at: usize, channel: &str| {
        trace
            .get(at)
            .is_some_and(|entry| entry["kind"] == "rust" && entry["channel"] == channel)
    };
    request(0, "engine_launch_settings_get")
        && request(1, "wine_valid")
        && trace[1]["reply"] == false
        && request(2, "wine_valid")
        && trace[2]["reply"] == true
}

/// The begin half Rust's step now answers for a game-wine-invalid case (quick 261205-0ya): the recorded trace
/// through the default wine's validity request, no finish half and no prefix update. The recordings stay as the
/// TS recorded them and the replay derives the step's new answer from them, as `golden_reconcile.rs`
/// `derive_step` did for quick 261204-wqi.
fn game_wine_invalid_begin_of(begin: &Value) -> Value {
    let trace: Vec<Value> = begin["trace"]
        .as_array()
        .map(|trace| trace.iter().take(3).cloned().collect())
        .unwrap_or_default();
    json!({ "split": "none", "trace": trace, "prefixUpdated": false })
}

/// The tree an early exit leaves (quick 261205-0ya): the case's seed alone, in `tree.json`'s shape. The `seed`
/// entries under `<HOME>/Games`, `<HOME>/bottles` and `<HOME>/engine` and their folders up to (not including) the
/// three roots, a folder `0755`, a file `0644` (or its seeded mode with the group and other write bits off) with the
/// sha256 of its text, sorted by path. Derived because the recorded tree of a game-wine-invalid case is the one the
/// TS left after carrying on; the rule equals the recorded tree of every both-invalid case.
fn seed_tree_of(input: &Value) -> Vec<Value> {
    use sha2::{Digest, Sha256};

    const ROOTS: [&str; 3] = ["Games", "bottles", "engine"];
    let folder = |path: &str| json!({ "path": path, "kind": "dir", "mode": "0755" });
    let mut tree = std::collections::BTreeMap::<String, Value>::new();
    for entry in input["seed"].as_array().into_iter().flatten() {
        let Some(rel) = entry["path"]
            .as_str()
            .and_then(|path| path.strip_prefix("<HOME>/"))
        else {
            continue;
        };
        let Some(root) = ROOTS.iter().find(|root| {
            rel.strip_prefix(**root)
                .is_some_and(|rest| rest.starts_with('/'))
        }) else {
            continue;
        };
        // The folders between the root and the entry.
        let mut at = rel;
        while let Some((parent, _)) = at.rsplit_once('/') {
            if parent == *root {
                break;
            }
            tree.entry(parent.to_string())
                .or_insert_with(|| folder(parent));
            at = parent;
        }
        let made = if entry["dir"] == true {
            folder(rel)
        } else {
            let mode = entry["mode"]
                .as_str()
                .map_or(0o644, |mode| u32::from_str_radix(mode, 8).unwrap() & 0o7755);
            let digest = Sha256::digest(entry["text"].as_str().unwrap_or_default().as_bytes());
            json!({
                "path": rel, "kind": "file", "mode": format!("{mode:04o}"), "sha256": format!("{digest:x}")
            })
        };
        tree.insert(rel.to_string(), made);
    }
    tree.into_values().collect()
}

/// A case list is usable only at or above its floor: an empty or shrunken list is an error, so the replay
/// cannot pass by iterating nothing.
fn check_floor(what: &str, count: usize, floor: usize) -> Result<(), String> {
    if count < floor {
        return Err(format!(
            "{what}: scanned {count}, below the floor of {floor}"
        ));
    }
    Ok(())
}

fn platform_of(name: &str) -> Option<Platform> {
    match name {
        "linux" => Some(Platform::Linux),
        "mac" => Some(Platform::Mac),
        "windows" => Some(Platform::Windows),
        _ => None,
    }
}

fn class_of(site: &str) -> String {
    read_json(&fixtures().join("golden/classes.json"))[site]
        .as_str()
        .unwrap_or_else(|| panic!("{site} has no class in classes.json"))
        .to_string()
}

fn runtime() -> tokio::runtime::Runtime {
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap()
}

/// Which documented differences a run applied.
#[derive(Default)]
struct Used(BTreeSet<&'static str>);

// ---------------------------------------------------------------------------------------------
// The profile a case runs in
// ---------------------------------------------------------------------------------------------

/// The paths of a fake HOME: the placeholders the goldens use (`<HOME>`, `<APPFOLDER>`) as real paths and back.
struct Profile {
    root: PathBuf,
    env: Vec<(String, String)>,
}

impl Profile {
    fn of(home: &FakeHome) -> Profile {
        Profile {
            root: home.root().to_path_buf(),
            env: home
                .env()
                .into_iter()
                .map(|(k, v)| (k.to_string(), v.to_string_lossy().into_owned()))
                .collect(),
        }
    }

    fn app_folder(&self) -> PathBuf {
        self.root.join(".config").join("GameLib")
    }

    /// `<HOME>`, `<APPFOLDER>` and `<TOOLS>` (`<APPFOLDER>/tools`) in `text` as real paths.
    fn expand(&self, text: &str) -> String {
        text.replace("<TOOLS>", "<APPFOLDER>/tools")
            .replace("<APPFOLDER>", &self.app_folder().to_string_lossy())
            .replace("<HOME>", &self.root.to_string_lossy())
    }

    /// `value` with every string expanded.
    fn expand_value(&self, value: &Value) -> Value {
        match value {
            Value::String(text) => Value::String(self.expand(text)),
            Value::Array(items) => {
                Value::Array(items.iter().map(|v| self.expand_value(v)).collect())
            }
            Value::Object(fields) => Value::Object(
                fields
                    .iter()
                    .map(|(k, v)| (k.clone(), self.expand_value(v)))
                    .collect(),
            ),
            other => other.clone(),
        }
    }

    /// Every profile root in `text` replaced by its placeholder (macOS `/var` is `/private/var`, so the
    /// canonical root is listed too).
    fn normalise_text(&self, text: &str) -> String {
        let mut roots = vec![self.root.clone()];
        if let Ok(real) = std::fs::canonicalize(&self.root) {
            if real != self.root {
                roots.insert(0, real);
            }
        }
        let mut out = text.to_string();
        for root in roots {
            let app = root.join(".config").join("GameLib");
            out = out
                .replace(app.to_string_lossy().as_ref(), "<APPFOLDER>")
                .replace(root.to_string_lossy().as_ref(), "<HOME>");
        }
        out.replace("<APPFOLDER>/tools", "<TOOLS>")
    }

    fn normalise(&self, value: &Value) -> Value {
        match value {
            Value::String(text) => Value::String(self.normalise_text(text)),
            Value::Array(items) => Value::Array(items.iter().map(|v| self.normalise(v)).collect()),
            Value::Object(fields) => Value::Object(
                fields
                    .iter()
                    .map(|(k, v)| (k.clone(), self.normalise(v)))
                    .collect(),
            ),
            other => other.clone(),
        }
    }

    /// The process facts the TS pinned (`withPinnedBaseEnv`): the fake HOME's eight variables and a fixed
    /// `PATH`, `LANG` and `USER`; the crate itself reads none of them.
    fn host(&self, facts: &Value) -> PrepareHost {
        let mut env = Map::new();
        for (key, value) in &self.env {
            env.insert(key.clone(), json!(value));
        }
        env.insert("PATH".into(), json!("/usr/bin:/bin"));
        env.insert("LANG".into(), json!("C.UTF-8"));
        env.insert("USER".into(), json!("gamelib-oracle"));
        serde_json::from_value(json!({
            "wine": { "env": env },
            "steamDeckGameMode": facts["steamDeckGameMode"],
            "flatpak": facts["flatpak"],
            "flatpakRuntimeVersion": facts["flatpakRuntimeVersion"],
        }))
        .unwrap()
    }
}

struct Rig {
    _home: FakeHome,
    profile: Profile,
    ctx: LaunchCtx,
    log: Arc<RecordingLog>,
    ui: Arc<RecordingUi>,
    emitter: Arc<RecordingEmitter>,
    runner: Arc<ScriptedSpecRunner>,
    replay: Arc<Replay>,
    _exchanges: tempfile::TempDir,
}

impl Rig {
    fn new(
        home: FakeHome,
        platform: Platform,
        epic_exchange: Option<&str>,
        online: bool,
        runner: ScriptedSpecRunner,
    ) -> Rig {
        let runner = Arc::new(runner);
        Rig::with_proc(
            home,
            platform,
            epic_exchange,
            online,
            runner.clone(),
            runner,
        )
    }

    /// A rig whose spawn seam is `proc` (a wrapper over the scripted `runner`, which still records the spawns).
    fn with_proc(
        home: FakeHome,
        platform: Platform,
        epic_exchange: Option<&str>,
        online: bool,
        runner: Arc<ScriptedSpecRunner>,
        proc: Arc<dyn SpecRunner>,
    ) -> Rig {
        let profile = Profile::of(&home);
        let root = profile.root.clone();
        let app_folder = profile.app_folder();
        // The Epic status request is served from the recorded exchange; every other case replays an empty list,
        // so a request the case did not script fails it.
        let exchanges = tempfile::tempdir().unwrap();
        match epic_exchange {
            Some(id) => {
                let source = fixtures().join("recorded/epic_status").join(id);
                for entry in std::fs::read_dir(&source).unwrap() {
                    let entry = entry.unwrap();
                    std::fs::copy(entry.path(), exchanges.path().join(entry.file_name())).unwrap();
                }
            }
            None => std::fs::write(exchanges.path().join("exchanges.json"), "[]").unwrap(),
        }
        let replay = Arc::new(Replay::from_case(exchanges.path()).unwrap());
        let log = Arc::new(RecordingLog::new());
        let ui = Arc::new(RecordingUi::new());
        let emitter = Arc::new(RecordingEmitter::new());
        let engine = EngineCtx::new(
            Arc::new(StoreHost::new()),
            Arc::new(SystemClock),
            platform,
            EnginePaths {
                tools_path: app_folder.join("tools"),
                user_data: root
                    .join("Library")
                    .join("Application Support")
                    .join("GameLib"),
                app_folder: app_folder.clone(),
                user_home: root.clone(),
                temp: root.join("tmp"),
            },
            Shutdown::new(),
        )
        .with_proc(proc)
        .with_fetch(replay.clone())
        .with_ui(ui.clone())
        .with_emitter(emitter.clone())
        .with_log(log.clone())
        .with_i18n(Arc::new(gamelib_i18n::Catalog::load(&locales_dir(), "en")))
        .with_app_version(ORACLE_VERSION)
        .with_online(online);
        let engine = Arc::new(engine);
        let knownfix = Arc::new(KnownFixCtx::new(
            engine.clone(),
            None,
            "https://relay.test",
            ORACLE_VERSION,
        ));
        // `<TOOLS>/runtimes` is the wine runtime path (the harness's own layout).
        let wine = Arc::new(WineCtx::new(
            engine.clone(),
            app_folder.join("tools").join("runtimes"),
        ));
        let info = Arc::new(InfoCtx::new(
            Arc::new(StoreHost::new()),
            Arc::new(SystemClock),
            InfoPlatform::Linux,
            InfoPaths {
                app_folder: app_folder.clone(),
                user_data: app_folder,
                temp: root.join("tmp"),
                public_dir: None,
            },
            ORACLE_VERSION.to_string(),
            Shutdown::new(),
            Arc::new(ReqwestHttp::new()),
        ));
        Rig {
            ctx: LaunchCtx::new(engine, knownfix, wine, info),
            profile,
            _home: home,
            log,
            ui,
            emitter,
            runner,
            replay,
            _exchanges: exchanges,
        }
    }
}

// ---------------------------------------------------------------------------------------------
// The scripted spawns and the case's arguments
// ---------------------------------------------------------------------------------------------

/// The runner a case's input scripts: the CrossOver bottle query (its stderr, or a spawn that could not start)
/// and the gamescope help probe, answered with what the recorded spawn's child answered.
fn scripted_runner(
    input: &Value,
    expected_spawns: &Value,
    base_env: Vec<(String, String)>,
    wine_bin: &str,
) -> ScriptedSpecRunner {
    let mut runner = ScriptedSpecRunner::new(base_env);
    if let Some(bottle) = input["crossoverBottle"].as_object() {
        let output = match bottle.get("spawnError").and_then(Value::as_str) {
            Some(reason) => SpecOutput {
                code: None,
                stderr: reason.to_string(),
                ..SpecOutput::default()
            },
            None => SpecOutput {
                code: Some(0),
                stderr: bottle["stderr"].as_str().unwrap_or_default().to_string(),
                ..SpecOutput::default()
            },
        };
        let bottle_name = input["gameSettings"]["wineCrossoverBottle"]
            .as_str()
            .unwrap_or_default()
            .to_string();
        runner = runner.on(
            wine_bin,
            &["--bottle", &bottle_name, "--verbose", "whoami"],
            output,
        );
    }
    for spawn in expected_spawns.as_array().into_iter().flatten() {
        if spawn["callSite"] == "prepare_launch.gamescope_help" {
            let result = &spawn["result"];
            runner = runner.on(
                GAMESCOPE,
                &["--help"],
                SpecOutput {
                    code: result["code"].as_i64().map(|c| c as i32),
                    stderr: result["stderr"].as_str().unwrap_or_default().to_string(),
                    timed_out: result["timedOut"].as_bool().unwrap_or(false),
                    ..SpecOutput::default()
                },
            );
        }
    }
    runner
}

/// `PrepareLaunchArgs` from the facts the TS recorded: the game info, the settings and the TS-only facts.
fn args_of(profile: &Profile, input: &Value) -> PrepareLaunchArgs {
    let info = &input["gameInfo"];
    let mut args = json!({
        "settings": profile.expand_value(&input["gameSettings"]),
        "runner": input["runner"],
        "appName": info["app_name"],
        "title": info["title"],
        "canRunOffline": info["canRunOffline"].as_bool().unwrap_or(false),
        "isNative": input["isNative"],
        "storeExpired": input["storeExpired"],
    });
    let fields = args.as_object_mut().unwrap();
    if let Some(app) = info["thirdPartyManagedApp"].as_str() {
        fields.insert("thirdPartyManagedApp".into(), json!(app));
    }
    // `isStore(gameInfo, 'sideload') ? folder_name : install.install_path`.
    let install = if input["runner"] == "sideload" {
        info["folder_name"].as_str()
    } else {
        info["install"]["install_path"].as_str()
    };
    if let Some(path) = install {
        fields.insert("installPath".into(), json!(profile.expand(path)));
    }
    if input["runner"] == "legendary" {
        if let Some(namespace) = info["namespace"].as_str() {
            fields.insert("namespace".into(), json!(namespace));
        }
    }
    serde_json::from_value(args).unwrap_or_else(|e| panic!("the case's arguments: {e}"))
}

// ---------------------------------------------------------------------------------------------
// Comparisons
// ---------------------------------------------------------------------------------------------

/// The spawn the Rust side made, in the golden's `spawns.json` vocabulary (the fields the Rust runner has: the
/// program, argv, limit, environment difference, directory and result, plus the class of its call site).
fn spawn_value(spawn: &gamelib_engine::testing::RecordedSpawn) -> Value {
    let site = match spawn.label {
        "gamescope-help" => "prepare_launch.gamescope_help",
        "wine-command" => "prepare_launch.crossover_bottle_folder",
        other => panic!("a spawn under an unknown label: {other}"),
    };
    spawn_value_at(spawn, site)
}

/// [`spawn_value`] for a spawn whose call site the caller knows.
fn spawn_value_at(spawn: &gamelib_engine::testing::RecordedSpawn, site: &str) -> Value {
    let mut result = json!({
        "code": spawn.result.code,
        "stdout": spawn.result.stdout,
        "stderr": spawn.result.stderr,
    });
    if spawn.result.timed_out {
        result["timedOut"] = json!(true);
    }
    // The TS reported a program that could not start as `{ error }` with an empty stderr.
    if spawn.result.code.is_none()
        && !spawn.result.timed_out
        && spawn.result.stderr.starts_with("spawn ")
    {
        result["error"] = json!(spawn.result.stderr);
        result["stderr"] = json!("");
    }
    json!({
        "callSite": site,
        "program": spawn.program,
        "argv": spawn.argv,
        "timeoutMs": spawn.timeout.map(|t| t.as_millis() as u64),
        "envDiff": { "set": spawn.env_set, "unset": spawn.env_unset },
        "cwd": spawn.cwd.as_ref().map(|p| p.to_string_lossy().into_owned()),
        "result": result,
        "class": class_of(site),
    })
}

/// The golden spawn reduced to the fields the Rust runner has (`replaceEnv`, `resolveOn`, `timeoutNone` and
/// `windowsHide` are options of the TS spawn wrapper; the Rust seam's twins are fixed by its own tests).
fn golden_spawn_value(spawn: &Value) -> Value {
    let mut out = Map::new();
    for key in [
        "callSite",
        "program",
        "argv",
        "timeoutMs",
        "envDiff",
        "cwd",
        "result",
        "class",
    ] {
        out.insert(key.to_string(), spawn[key].clone());
    }
    Value::Object(out)
}

/// Whether Rust's `got` line is the fixed-text twin of the TS `want` line (`epic-status-log-fixed-text`):
/// the unreachable warning leaves the transport code out.
fn same_epic_unreachable(want: &str, got: &str) -> bool {
    const UNREACHABLE: &str = "Could not reach the Epic status page";
    if !want.starts_with(UNREACHABLE) {
        return false;
    }
    let (Some(open), Some(close)) = (want.find(" ( "), want.find(" ),")) else {
        return false;
    };
    got == format!("{}{}", &want[..open], &want[close + 2..])
}

/// The app's own log lines and the notification of a case, compared with the golden's events.
fn compare_events(id: &str, rig: &Rig, events: &Value, used: &mut Used) -> Result<(), String> {
    let mut want_lines: Vec<(String, String)> = Vec::new();
    let mut want_notes: Vec<(String, String)> = Vec::new();
    for event in events.as_array().unwrap() {
        match event["kind"].as_str().unwrap() {
            "backend-log" => {
                let text = event["text"].as_str().unwrap().to_string();
                if text.starts_with("Wine command failed to run:") {
                    used.0.insert("wine-spawn-failure-line");
                    continue;
                }
                want_lines.push((event["level"].as_str().unwrap().to_string(), text));
            }
            "notification" => want_notes.push((
                event["title"].as_str().unwrap().to_string(),
                event["body"].as_str().unwrap().to_string(),
            )),
            "online-monitor" | "hook" => {
                used.0.insert("observation-points");
            }
            other => {
                return Err(format!(
                    "{id}: an event kind this replay does not handle: {other}"
                ))
            }
        }
    }
    let got_lines: Vec<(String, String)> = rig
        .log
        .lines()
        .into_iter()
        .map(|(level, text)| {
            let level = if level == "warn" { "warning" } else { level };
            (level.to_string(), rig.profile.normalise_text(&text))
        })
        .collect();
    if want_lines.len() != got_lines.len() {
        return Err(format!(
            "{id}: log lines want {want_lines:?} got {got_lines:?}"
        ));
    }
    for (want, got) in want_lines.iter().zip(&got_lines) {
        if want.0 != got.0 {
            return Err(format!("{id}: log line level want {want:?} got {got:?}"));
        }
        if want.1 == got.1 {
            continue;
        }
        if same_epic_unreachable(&want.1, &got.1) {
            used.0.insert("epic-status-log-fixed-text");
            continue;
        }
        return Err(format!("{id}: log line want {want:?} got {got:?}"));
    }
    let got_notes: Vec<(String, String)> = rig
        .ui
        .events()
        .into_iter()
        .map(|event| match event {
            UiEvent::Notify { title, body } => (title, body),
            other => panic!("{id}: an unexpected UI call {other:?}"),
        })
        .collect();
    if want_notes != got_notes {
        return Err(format!(
            "{id}: notifications want {want_notes:?} got {got_notes:?}"
        ));
    }
    Ok(())
}

/// One run of the step over a recorded case directory: the rig it ran on, the recorded spawn script, the
/// in-process calls it made (as requests) and the step's own answer.
struct PrepareRun {
    rig: Rig,
    expected_spawns: Value,
    calls: Vec<Value>,
    outcome: Result<PrepareLaunchReply, String>,
}

/// Run `prepare_launch` for the case in `dir` over `input` (the recorded `input.json`, or an edit of it).
/// The scripted runner, the CrossOver wine seed and the HOME all come from the case's own recording.
fn run_prepare(id: &str, dir: &Path, input: &Value) -> PrepareRun {
    let platform = platform_of(input["os"].as_str().unwrap()).expect("a known OS");
    assert_eq!(
        input["globalSettings"]["discordRPC"], false,
        "{id}: a case with Discord presence on"
    );

    // The runner is scripted over the fake HOME's own paths, so the HOME is made first.
    let home = FakeHome::new("launch-prepare-");
    let profile = Profile::of(&home);
    let expected_spawns = read_json(&dir.join("spawns.json"));
    let wine_bin = profile.expand(
        input["gameSettings"]["wineVersion"]["bin"]
            .as_str()
            .unwrap_or_default(),
    );
    if input["crossoverBottle"].is_object() {
        // The CrossOver wine has to exist for `validWine` to let the query run.
        std::fs::create_dir_all(Path::new(&wine_bin).parent().unwrap()).unwrap();
        std::fs::write(&wine_bin, "").unwrap();
    }
    let runner = scripted_runner(input, &expected_spawns, profile.env.clone(), &wine_bin);
    let epic = input["epicStatusExchange"].as_str();
    let rig = Rig::new(
        home,
        platform,
        epic,
        input["onlineMonitor"].as_bool().unwrap(),
        runner,
    );

    let args = args_of(&rig.profile, input);
    let host = rig.profile.host(&input["host"]);
    let mut deps = ScriptedPrepareDeps::new(&rig.ctx, &host.wine);
    deps.system_info = Some(system_info_text(&input["systemInfo"], platform));
    deps.anticheat = input["anticheat"].clone();
    for (name, path) in input["executables"].as_object().unwrap() {
        deps.executables
            .insert(name.clone(), path.as_str().map(str::to_string));
    }
    deps.runtime_installed = input["umu"]["installed"].as_bool().unwrap();
    deps.download_answer = input["umu"]["downloadAnswer"].as_bool().unwrap();

    let outcome = runtime()
        .block_on(prepare_launch(&rig.ctx, &deps, args, &host))
        .map_err(|e| format!("{id}: the step failed: {e}"));
    let calls = deps.calls().iter().map(|call| call.to_request()).collect();
    PrepareRun {
        rig,
        expected_spawns,
        calls,
        outcome,
    }
}

/// Replays one case. `Ok(true)` when the case is one `disable-umu-setting-ignored` adds the umu download to.
fn replay_case(case: &Value, used: &mut Used) -> Result<bool, String> {
    let id = case["id"].as_str().unwrap();
    let dir = golden_dir().join("expected").join(id);
    let mut input = read_json(&dir.join("input.json"));
    used.0.insert("discord-rpc-dropped");
    let umu_disabled = input["gameSettings"]["disableUMU"] == true;
    let linux = input["os"] == "linux";
    // No settings reader hands the retired key over, and only the Linux log dump keeps every key.
    if !linux {
        if let Some(settings) = input["gameSettings"].as_object_mut() {
            if settings.remove("disableUMU").is_some() {
                used.0.insert(DISABLE_UMU_DELTA);
            }
        }
    }
    let asks_for_umu = linux && umu_disabled && input["onlineMonitor"] == true;
    let PrepareRun {
        rig,
        expected_spawns,
        calls: got_calls,
        outcome,
    } = run_prepare(id, &dir, &input);
    let epic = input["epicStatusExchange"].as_str();
    let reply = outcome?;

    let want_result = read_json(&dir.join("result.json"));
    if want_result != reply.result_value() {
        return Err(format!(
            "{id}: result want {want_result} got {}",
            reply.result_value()
        ));
    }

    let mut want_log = read_json(&dir.join("log.json"));
    if swap_empty_anticheat_entries(&mut want_log) > 0 {
        used.0.insert(EMPTY_ANTICHEAT_DELTA);
    }
    let got_log = rig
        .profile
        .normalise(&serde_json::to_value(&reply.log).unwrap());
    if want_log != got_log {
        return Err(format!("{id}: log want {want_log} got {got_log}"));
    }

    let want_spawns: Vec<Value> = expected_spawns
        .as_array()
        .unwrap()
        .iter()
        .map(golden_spawn_value)
        .collect();
    let got_spawns: Vec<Value> = rig
        .runner
        .spawns()
        .iter()
        .map(|spawn| rig.profile.normalise(&spawn_value(spawn)))
        .collect();
    if want_spawns != got_spawns {
        return Err(format!(
            "{id}: spawns want {}\n got {}",
            Value::Array(want_spawns),
            Value::Array(got_spawns)
        ));
    }
    if !rig.runner.unscripted().is_empty() {
        return Err(format!(
            "{id}: an unscripted spawn: {:?}",
            rig.runner.unscripted()
        ));
    }

    // The requests: the Epic GET is the replay's (it fails on a request the recording lacks, and `finish` on a
    // recorded one that was not made); the rest are the in-process calls, in order.
    rig.replay
        .finish()
        .map_err(|problem| format!("{id}: {problem}"))?;
    let want_requests = read_json(&dir.join("requests.json"));
    let want_http = want_requests
        .as_array()
        .unwrap()
        .iter()
        .filter(|r| r["kind"] == "http")
        .count();
    if want_http != usize::from(epic.is_some()) {
        return Err(format!(
            "{id}: the golden recorded {want_http} GET(s) for exchange {epic:?}"
        ));
    }
    let mut want_calls: Vec<Value> = want_requests
        .as_array()
        .unwrap()
        .iter()
        .filter(|r| r["kind"] != "http")
        .cloned()
        .collect();
    if asks_for_umu {
        used.0.insert(DISABLE_UMU_DELTA);
        for channel in ["wine_runtime_is_installed", "wine_runtime_download"] {
            want_calls.push(json!({ "kind": "rust", "channel": channel, "args": ["umu"] }));
        }
    }
    if want_calls != got_calls {
        return Err(format!(
            "{id}: requests want {} got {}",
            Value::Array(want_calls),
            Value::Array(got_calls)
        ));
    }

    compare_events(id, &rig, &read_json(&dir.join("events.json")), used)?;
    Ok(asks_for_umu)
}

/// The text the system-information line prints, from the `SystemInformation` the TS scripted: the same
/// `format_system_info` the production deps use, over the recorded values.
fn system_info_text(info: &Value, platform: Platform) -> String {
    use gamelib_info::sysinfo::deck::SteamDeckInfo;
    use gamelib_info::sysinfo::gpu::PartialGpu;
    use gamelib_info::sysinfo::memory::MemoryInfo;
    use gamelib_info::sysinfo::pci_ids::GpuInfo;
    use gamelib_info::sysinfo::versions::SoftwareVersions;
    use gamelib_info::sysinfo::{SystemInformation, SystemProbe};

    let text = |value: &Value| value.as_str().unwrap_or_default().to_string();
    let optional = |value: &Value| value.as_str().map(str::to_string);
    let gpus = info["GPUs"]
        .as_array()
        .unwrap()
        .iter()
        .map(|gpu| GpuInfo {
            gpu: PartialGpu {
                vendor_id: text(&gpu["vendorId"]),
                device_id: text(&gpu["deviceId"]),
                subvendor_id: optional(&gpu["subvendorId"]),
                subdevice_id: optional(&gpu["subdeviceId"]),
                driver_version: optional(&gpu["driverVersion"]),
            },
            device_string: text(&gpu["deviceString"]),
            vendor_string: text(&gpu["vendorString"]),
        })
        .collect();
    let deck = &info["steamDeckInfo"];
    let steam_deck = if deck["isDeck"] == true {
        SteamDeckInfo::Deck {
            model: if deck["model"] == "OLED" {
                "OLED"
            } else {
                "LCD"
            },
            game_mode: deck["mode"] == "game",
        }
    } else {
        SteamDeckInfo::NotDeck
    };
    let memory = MemoryInfo {
        total: info["memory"]["total"].as_u64().unwrap(),
        used: info["memory"]["used"].as_u64().unwrap(),
    };
    let software = &info["softwareInUse"];
    let information = SystemInformation {
        total_formatted: text(&info["memory"]["totalFormatted"]),
        used_formatted: text(&info["memory"]["usedFormatted"]),
        probe: SystemProbe {
            cpu_model: text(&info["CPU"]["model"]),
            cores: info["CPU"]["cores"].as_u64().unwrap() as usize,
            memory,
            gpus,
            os_platform: match platform {
                Platform::Linux => "linux",
                Platform::Mac => "darwin",
                Platform::Windows => "win32",
            },
            os_name: text(&info["OS"]["name"]),
            os_version: text(&info["OS"]["version"]),
            steam_deck,
            is_flatpak: info["isFlatpak"] == true,
            is_app_image: info["isAppImage"] == true,
        },
        software: SoftwareVersions {
            heroic_version: text(&software["heroicVersion"]),
            legendary_version: text(&software["legendaryVersion"]),
            gogdl_version: text(&software["gogdlVersion"]),
            comet_version: text(&software["cometVersion"]),
            nile_version: text(&software["nileVersion"]),
        },
    };
    let info_platform = match platform {
        Platform::Linux => InfoPlatform::Linux,
        Platform::Mac => InfoPlatform::Mac,
        Platform::Windows => InfoPlatform::Windows,
    };
    gamelib_info::sysinfo::format::format_system_info(&information, info_platform)
}

// ---------------------------------------------------------------------------------------------
// The replay
// ---------------------------------------------------------------------------------------------

/// The differences this file documents; each must be used by at least one case.
const DELTAS: [&str; 7] = [
    "observation-points",
    "epic-status-log-fixed-text",
    "wine-spawn-failure-line",
    "discord-rpc-dropped",
    "settings-key-order",
    EMPTY_ANTICHEAT_DELTA,
    DISABLE_UMU_DELTA,
];

#[test]
#[cfg(unix)]
fn every_golden_prepare_launch_case_replays() {
    let cases = read_json(&golden_dir().join("cases.json"));
    let cases = cases.as_array().expect("cases.json is an array");
    check_floor("golden prepare_launch", cases.len(), PREPARE_LAUNCH_FLOOR).unwrap();
    let manifest = read_json(&golden_dir().join("MANIFEST.json"));
    assert_eq!(
        manifest["count"].as_u64().unwrap() as usize,
        cases.len(),
        "MANIFEST count"
    );
    assert!(
        manifest["floor"].as_u64().unwrap() as usize <= PREPARE_LAUNCH_FLOOR,
        "the MANIFEST floor is above the one this file holds"
    );

    let mut failures = Vec::new();
    let mut used = Used::default();
    // The key order of the settings is never compared (JSON values are), so that delta is always in play.
    used.0.insert("settings-key-order");
    let mut compared = 0usize;
    let mut linux = 0usize;
    let mut umu_downloads = 0usize;
    for case in cases {
        linux += usize::from(case["os"] == "linux");
        compared += 1;
        match replay_case(case, &mut used) {
            Ok(asked) => umu_downloads += usize::from(asked),
            Err(problem) => failures.push(problem),
        }
    }
    println!(
        "golden prepare_launch: compared {compared} (linux {linux}) of {} floor {PREPARE_LAUNCH_FLOOR}",
        cases.len()
    );
    assert!(
        failures.is_empty(),
        "{} case(s) differ:\n{}",
        failures.len(),
        failures
            .iter()
            .take(8)
            .cloned()
            .collect::<Vec<_>>()
            .join("\n")
    );
    assert_eq!(compared, cases.len());
    assert!(linux > 0, "the Linux cases are in the replay");
    assert_eq!(umu_downloads, DISABLE_UMU_DOWNLOAD_CASES);
    for delta in DELTAS {
        assert!(
            used.0.contains(delta),
            "the delta {delta} was never used by a case"
        );
    }
}

/// The recorded Linux cases whose gamescope group builds a command (upscaling or limiter on, a non-empty
/// `gameScopeCommand` in the recorded result), as `(id, directory, input)`.
fn gamescope_cases() -> Vec<(String, PathBuf, Value)> {
    let cases = read_json(&golden_dir().join("cases.json"));
    let mut found = Vec::new();
    for case in cases.as_array().expect("cases.json is an array") {
        let id = case["id"].as_str().unwrap().to_string();
        let dir = golden_dir().join("expected").join(&id);
        let input = read_json(&dir.join("input.json"));
        let group = &input["gameSettings"]["gamescope"];
        let on = |key: &str| group[key].as_bool().unwrap_or(false);
        let builds = read_json(&dir.join("result.json"))["gameScopeCommand"]
            .as_array()
            .is_some_and(|argv| !argv.is_empty());
        if input["os"] == "linux" && (on("enableUpscaling") || on("enableLimiter")) && builds {
            found.push((id, dir, input));
        }
    }
    found
}

/// A recorded gamescope group with the value fields as numbers, the empty ones as null and the switches as
/// 1 and 0: the forms a hand-edited `GamesConfig/<app>.json` can hold where the UI writes text.
fn make_gamescope_non_string(group: &mut Value) {
    const VALUES: [&str; 6] = [
        "gameWidth",
        "gameHeight",
        "upscaleWidth",
        "upscaleHeight",
        "fpsLimiter",
        "fpsLimiterNoFocus",
    ];
    const SWITCHES: [&str; 3] = ["enableUpscaling", "enableLimiter", "enableForceGrabCursor"];
    let group = group.as_object_mut().expect("a gamescope group");
    for key in VALUES {
        if let Some(number) = group[key]
            .as_str()
            .and_then(|text| text.parse::<u64>().ok())
        {
            group.insert(key.to_string(), json!(number));
        }
    }
    for (_, value) in group.iter_mut() {
        if value.as_str() == Some("") {
            *value = Value::Null;
        }
    }
    for key in SWITCHES {
        if let Some(on) = group[key].as_bool() {
            group.insert(key.to_string(), json!(u8::from(on)));
        }
    }
}

/// The three lenient decoders of `GamescopeSettings` (the switches, the six value fields, and the method
/// and window type) against the recorded prepare_launch cases. The TS handed gamescope a number's
/// `String()` text, which is the text the string case recorded, and a null was the no flag an empty
/// string was. So every recorded Linux case that builds a gamescope command (upscaling 65, limiter 70),
/// re-run with its value fields as numbers (`gameWidth: 1280`), its empty fields as null and its switches
/// as 1 and 0, must answer its recorded result. The V8-recorded `golden/gamescope` cases (`recordedAt` in
/// `cases.json`) are the evidence for each form. The one field the TS still threw on, a non-text
/// `additionalOptions`, still fails.
#[test]
#[cfg(unix)]
fn a_non_string_gamescope_setting_answers_the_recorded_text_case() {
    let mut failures = Vec::new();
    let (mut replayed, mut upscaling, mut limiter) = (0usize, 0usize, 0usize);
    let cases = gamescope_cases();
    for (id, dir, input) in &cases {
        let mut input = input.clone();
        let is_upscaling = input["gameSettings"]["gamescope"]["enableUpscaling"] == true;
        make_gamescope_non_string(&mut input["gameSettings"]["gamescope"]);
        let run = run_prepare(id, dir, &input);
        replayed += 1;
        upscaling += usize::from(is_upscaling);
        limiter += usize::from(!is_upscaling);
        match run.outcome {
            Err(problem) => failures.push(problem),
            Ok(reply) => {
                let want = read_json(&dir.join("result.json"));
                if want != reply.result_value() {
                    failures.push(format!(
                        "{id}: result want {want} got {}",
                        reply.result_value()
                    ));
                } else if let Err(problem) = run.rig.replay.finish() {
                    failures.push(format!("{id}: {problem}"));
                }
            }
        }
    }
    println!(
        "golden prepare_launch non-string gamescope: replayed {replayed} (upscaling {upscaling}, limiter {limiter})"
    );
    assert!(
        failures.is_empty(),
        "{} case(s) differ:\n{}",
        failures.len(),
        failures
            .iter()
            .take(8)
            .cloned()
            .collect::<Vec<_>>()
            .join("\n")
    );
    assert_eq!((replayed, upscaling, limiter), (135, 65, 70));

    // The TS split the additional options with shlex, which threw on a number, so the step fails too.
    let (id, dir, input) = &cases[0];
    let mut input = input.clone();
    input["gameSettings"]["gamescope"]["additionalOptions"] = json!(1);
    let problem = run_prepare(id, dir, &input)
        .outcome
        .expect_err("a non-text additionalOptions fails the step");
    assert!(
        problem.contains("additional options"),
        "the error names the additional options: {problem}"
    );
}

#[test]
fn an_empty_case_list_is_below_the_floor() {
    assert!(check_floor("golden prepare_launch", 0, PREPARE_LAUNCH_FLOOR).is_err());
    assert!(check_floor(
        "golden prepare_launch",
        PREPARE_LAUNCH_FLOOR,
        PREPARE_LAUNCH_FLOOR
    )
    .is_ok());
}

#[test]
#[cfg(not(unix))]
fn the_prepare_launch_replay_is_unix_only() {
    println!("golden prepare_launch: skipped on this platform (POSIX recordings, WR-10)");
}

/// Whether a log part, or a part nested in it, is a string that reads `Anticheats: ` with only whitespace after it.
fn holds_empty_anticheats_text(part: &Value) -> bool {
    match part {
        Value::String(text) => text
            .strip_prefix("Anticheats: ")
            .is_some_and(|rest| rest.trim().is_empty()),
        Value::Array(parts) => parts.iter().any(holds_empty_anticheats_text),
        _ => false,
    }
}

/// The recorded delta of the empty anti-cheat list (quick 261203-nwz): `deltas.json` names it with a reason that
/// opens with the quick id, and the replay's swap reaches exactly the recorded cases whose input list is empty, one
/// entry each, leaving no `Anticheats: ` entry with an empty value. Reads the recordings and never the op, so it
/// runs on every platform.
#[test]
fn the_prepare_launch_deltas_file_records_the_empty_anticheat_list() {
    let deltas = read_json(&golden_dir().join("deltas.json"));
    let deltas = deltas.as_object().expect("deltas.json is an object");
    assert_eq!(
        deltas.keys().map(String::as_str).collect::<BTreeSet<_>>(),
        BTreeSet::from([
            EMPTY_ANTICHEAT_DELTA,
            "discord-rpc-dropped",
            DISABLE_UMU_DELTA
        ])
    );
    let umu_reason = deltas[DISABLE_UMU_DELTA]
        .as_str()
        .expect("the reason is a string");
    assert!(umu_reason.starts_with("quick 261227-k0y:"), "{umu_reason}");
    let reason = deltas[EMPTY_ANTICHEAT_DELTA]
        .as_str()
        .expect("the reason is a string");
    assert!(reason.starts_with("quick 261203-nwz:"), "{reason}");
    assert!(!reason.contains("<HOME>"), "{reason}");

    let cases = read_json(&golden_dir().join("cases.json"));
    let cases = cases.as_array().expect("cases.json is an array");
    check_floor("golden prepare_launch", cases.len(), PREPARE_LAUNCH_FLOOR).unwrap();
    let mut total = 0usize;
    for case in cases {
        let id = case["id"].as_str().unwrap();
        let dir = golden_dir().join("expected").join(id);
        let input = read_json(&dir.join("input.json"));
        let mut log = read_json(&dir.join("log.json"));
        let empty_list = input["anticheat"]["anticheats"]
            .as_array()
            .is_some_and(Vec::is_empty);
        let swapped = swap_empty_anticheat_entries(&mut log);
        assert_eq!(swapped, usize::from(empty_list), "{id}");
        total += swapped;
        for entry in log.as_array().expect("log.json is an array") {
            assert!(
                !holds_empty_anticheats_text(&entry["parts"]),
                "{id}: {entry}"
            );
        }
    }
    assert_eq!(total, EMPTY_ANTICHEAT_CASES);
}

// =============================================================================================
// golden/prepare_wine, the begin half (88.1-12) and the finish half (88.1-13)
// =============================================================================================
//
// `prepare_wine_begin` replays the `begin.json` half of every `golden/prepare_wine` case: the ordered trace of
// `prepareWineLaunch` up to the store-setup point, cut by the rule 88.1-03 recorded. What a case compares:
//
// - the reply: success, failureReason (`result.json` of the early exits, which end inside this half),
//   `prefixUpdated`, the launch settings it hands to the finish step (the engine overlay's answer) and the
//   launch log lines in order, where the TS's `isOverlayEnabled` hook call and its `EOS Overlay:` line are the
//   reply's `{ slot: "eosOverlay" }` entry;
// - the in-process calls that stand for the TS's `rustInvoke` requests, in order: the engine's launch settings,
//   the game wine's and the default wine's validity, and the winetricks list;
// - the spawns of the wine prefix creation and of the CrossOver bottle query: program, argv, time limit, the
//   whole environment (the scripted runner's base environment is empty, as the TS tracer's was), working
//   directory and result, each with its class from `golden/classes.json` (D-21: every one is a Helper spawn
//   through gamelib-wine's command core);
// - the in-app dialog of a missing CrossOver bottle through a recording `EngineUi`: the window raise and one
//   `ERROR` dialog, no system notification;
// - the app's own log lines;
// - the tree afterwards (`tree.json`): the prefix, bottle and engine folders under the fake HOME, with the
//   `installed_games` bytes. A wineboot is scripted to leave what a real one leaves (the prefix files), as in
//   the TS oracle. The finish half's own work (the GOG dummy under `drive_c/ProgramData`) is not in this tree.
//
// Documented differences (each must be used by at least one case, or the replay fails):
// - `in-process-wine-valid`: the TS asked the `wine_valid` channel again from inside `verifyWinePrefix` and the
//   wine command (once or twice per prefix check); both run in process now, so the calls are not requests.
// - `eos-overlay-slot`: the TS called the runner's `isOverlayEnabled` hook and logged its answer in place; the
//   step returns the slot and the adapter (88.1-15) fills it from the same hook.
// - `adapter-writes-prefix-line`: `Created/Updated Wineprefix at <prefix>` names a path, so it stays the
//   adapter's app-log line (written when `prefixUpdated` is true, from the reply's `updatedFolder`); the step
//   logs no path. The replay proves the line is there exactly when the step says the prefix was updated.
// - `wine-spawn-failure-line`: as in the prepare_launch replay, the TS command runner logged
//   `Wine command failed to run: ...` when the CrossOver query could not start; Rust logs nothing there.
// - `dialog-without-ack-id`: the TS dialog carried no acknowledgement id (`null`); the Rust frame carries the
//   empty one the wine installer's error dialog carries, since the launch waits for no confirmation.
// - `game-wine-invalid-stops-early` (`golden/prepare_wine/deltas.json`, quick 261205-0ya): the TS carried on with
//   an invalid game wine when the default wine was valid; Rust's step stops at the wine check with the both-invalid
//   answer. The replay derives the 23 recorded cases (`GAME_WINE_INVALID_CASES`) as that early exit: the begin
//   trace through the default wine's validity request, no finish half, `{ "success": false }` and the seed's tree.
// - `crossover-bottle-line-names-the-bottle` (`golden/prepare_wine/deltas.json`, quick 261206-dgv): the TS named
//   the stored prefix on a CrossOver launch, a folder CrossOver never uses; Rust's reply names the bottle folder
//   and the bottle, so the line reads `Updated CrossOver bottle "<name>" at <folder>`. The replay derives the 42
//   recorded lines (`CROSSOVER_BOTTLE_LINE_CASES`) from each recording's `--bottle` argument and reported folder.
//
// Rig facts (not differences): the TS oracle put `<HOME>/bin/umu-run` on the PATH through its executable seam
// and left `PATH` itself pinned, while Rust finds umu on the host's `PATH`; the replay prepends `<HOME>/bin` to
// the host `PATH` of a umu case and removes it again from the recorded spawn's `PATH` before comparing.
//
// The finish half (88.1-13) runs in the same rig as the begin half, right after it, over the tree the begin half
// left, with the settings and `prefixUpdated` the begin step answered: `prepare_wine_finish` replays the
// `finish.json` half, so the two together are the whole `prepareWineLaunch`. A finish case compares:
//
// - the reply (`result.json`): success, `envVars` (the wine env with the known-fix env merged over it) and
//   `knownFixEnv`, and the per-game log lines (the known-fix env line);
// - the in-process calls that stand for the TS's `rustInvoke` requests, in order and with their whole arguments:
//   the known-fix registry and overlay env, the winetricks verbs, the tool-settings resolver and the wine
//   command on the game of each `runInPrefix` program, the DXVK family, the runtime checks and downloads and the
//   deadline arm;
// - the `gameStatusUpdate` pushes through the engine context's emitter, with the TS names and shapes;
// - the spawns of the GOG dummy (`winepath`, `sc create`) and of any prefix check the wine command runs, with the
//   whole environment, time limit, class and result;
// - the app's own log lines, and the tree afterwards, now the whole run's (the GOG dummy included).
//
// Documented differences of the finish half (each must be used by at least one case, or the replay fails):
// - `game-status-bus-emit`: the TS sent each `gameStatusUpdate` to the renderer and also emitted it on an
//   in-process bus; nothing listens there (D-23), so only the renderer push is made. The replay requires each
//   bus emit to follow its renderer push, and compares the pushes.
// - `online-monitor-observation`: the TS's `online-monitor` entries are how often it asked the monitor; the
//   step reads the one answer the shell passes, and the downloads it gates are compared through the calls.
// - `galaxy-dummy-skips-empty-winepath` (`golden/prepare_wine/deltas.json`, quick 261128-a20): the TS logged
//   `Couldn't get wine path for <path>.` and then, copying to `''`, the `Failed to install GalaxyCommunication
//   dummy into the prefix: Error: ENOENT ...` line; Rust skips the step with one fixed warning, and the replay
//   swaps the recorded pair for it. Amended by quick 261205-0ya: 4 of its 23 recorded pairs
//   (`GAME_WINE_INVALID_GALAXY_CASES`) are in game-wine-invalid cases, whose finish halves are no longer replayed,
//   so the replay swaps the pair in 19.
// - `settle-warning-fixed-text`: the TS's registry, overlay env and deadline warnings carried the rejection's
//   `Error: ...` text; Rust's carry none.
// - `tier1-env-line-key-order`: the known-fix env line lists the tier-1 variables in the order the fix file
//   holds them in the TS (a JavaScript object keeps insertion order); the reader's maps are ordered by key, so
//   Rust lists them sorted. The line is a log; the environment itself is a map and is compared whole. The
//   replay compares the two lines with their tier-1 items sorted.

#[cfg(unix)]
mod wine_begin_replay {
    use std::collections::{BTreeMap, BTreeSet};
    use std::os::unix::fs::PermissionsExt;

    use gamelib_engine::testing::RecordedSpawn;
    use gamelib_engine::tool_settings::ToolSettingsResult;
    use gamelib_launch::prepare::wine_begin::{prepare_wine_begin, PrepareWineBeginArgs};
    use gamelib_launch::prepare::wine_finish::{prepare_wine_finish, PrepareWineFinishArgs};
    use gamelib_wine::tools::ToolsHost;
    use gamelib_wine::wine_cmd::{WineHost, WineInstallation};
    use serde::Deserialize;
    use sha2::{Digest, Sha256};

    use super::*;

    /// `golden/prepare_wine` holds 391 cases, the MANIFEST floor; a later edit may raise this, never lower it.
    const PREPARE_WINE_FLOOR: usize = 391;

    /// 339 of the 391 cases run past the begin half. 52 end in it: 30 recorded early exits and 22 game-wine-invalid
    /// cases derived as early exits by quick 261205-0ya (the 23rd, `mac-crossover-010`, was a recorded early exit).
    const FINISH_HALVES_FLOOR: usize = 339;

    const DELTAS: [&str; 12] = [
        "in-process-wine-valid",
        "eos-overlay-slot",
        "adapter-writes-prefix-line",
        "wine-spawn-failure-line",
        "dialog-without-ack-id",
        "game-status-bus-emit",
        "online-monitor-observation",
        GALAXY_DUMMY_SKIP_DELTA,
        "settle-warning-fixed-text",
        "tier1-env-line-key-order",
        GAME_WINE_INVALID_DELTA,
        CROSSOVER_BOTTLE_LINE_DELTA,
    ];

    fn wine_dir() -> PathBuf {
        fixtures().join("golden/prepare_wine")
    }

    /// The Darwin release the shell would read on a Mac that runs a toolkit (`isMacSonomaOrHigher`).
    const DARWIN_RELEASE: &str = "24.0.0";

    /// A runner that makes what a real `wineboot --init` or `umu-run createprefix` leaves behind (the TS
    /// oracle's scripted wineboot did the same), then answers from the scripted one.
    struct PrefixMakingRunner {
        inner: Arc<ScriptedSpecRunner>,
        prefix: PathBuf,
        kind: String,
        /// Where `winepath` says the GOG dummy lives, when a case has it installed already: the oracle's
        /// scripted `winepath` left that file behind once the prefix existed.
        installed_dummy: Option<PathBuf>,
    }

    impl PrefixMakingRunner {
        /// `createPrefix` of the oracle: the folders and the empty files of a complete prefix of this type.
        fn make(&self) {
            let (dirs, files): (&[&str], &[&str]) = if self.kind == "proton" {
                (
                    &["pfx/dosdevices", "pfx/drive_c"],
                    &[
                        "pfx.lock",
                        "tracked_files",
                        "version",
                        "config_info",
                        "pfx/system.reg",
                        "pfx/user.reg",
                        "pfx/userdef.reg",
                    ],
                )
            } else {
                (
                    &["dosdevices", "drive_c"],
                    &["system.reg", "user.reg", "userdef.reg"],
                )
            };
            for dir in dirs {
                std::fs::create_dir_all(self.prefix.join(dir)).unwrap();
            }
            for file in files {
                let path = self.prefix.join(file);
                std::fs::create_dir_all(path.parent().unwrap()).unwrap();
                std::fs::write(path, "").unwrap();
            }
        }
    }

    impl SpecRunner for PrefixMakingRunner {
        fn run(&self, spec: ProcSpec, on_line: Option<LineSink>) -> BoxFuture<SpecOutput> {
            if spec
                .argv
                .iter()
                .any(|arg| arg == "wineboot" || arg == "createprefix")
            {
                self.make();
            }
            if let Some(dest) = &self.installed_dummy {
                if spec.argv.iter().any(|arg| arg == "winepath") {
                    std::fs::create_dir_all(dest.parent().unwrap()).unwrap();
                    std::fs::write(dest, "MZ already installed").unwrap();
                }
            }
            self.inner.run(spec, on_line)
        }
    }

    /// One entry of the tree snapshot, in `snapshotTree`'s shape.
    fn tree_entry(path: &Path, rel: &str) -> Value {
        let meta = std::fs::symlink_metadata(path).unwrap();
        // The owner and execute bits stay, the group and other write bits go (the TS snapshot's umask rule).
        let mode = format!("{:04o}", meta.permissions().mode() & 0o7755);
        if meta.is_dir() {
            json!({ "path": rel, "kind": "dir", "mode": mode })
        } else {
            let digest = Sha256::digest(std::fs::read(path).unwrap());
            json!({ "path": rel, "kind": "file", "mode": mode, "sha256": format!("{digest:x}") })
        }
    }

    fn walk(dir: &Path, rel: &str, out: &mut Vec<Value>) {
        let mut names: Vec<_> = std::fs::read_dir(dir)
            .unwrap()
            .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        names.sort();
        for name in names {
            let path = dir.join(&name);
            let rel = format!("{rel}/{name}");
            out.push(tree_entry(&path, &rel));
            if std::fs::symlink_metadata(&path).unwrap().is_dir() {
                walk(&path, &rel, out);
            }
        }
    }

    /// `snapshotTree` of `<HOME>/Games`, `<HOME>/bottles` and `<HOME>/engine`, as `tree.json` holds them,
    /// without the paths `laid_out` names (the fake wines this replay made: the TS oracle scripted wine's
    /// validity and left no wine on disk).
    fn tree_of(profile: &Profile, laid_out: &BTreeSet<String>) -> Vec<Value> {
        let mut out = Vec::new();
        for root in ["Games", "bottles", "engine"] {
            let dir = profile.root.join(root);
            if dir.exists() {
                walk(&dir, root, &mut out);
            }
        }
        out.retain(|entry| !laid_out.contains(entry["path"].as_str().unwrap()));
        out.sort_by(|a, b| a["path"].as_str().cmp(&b["path"].as_str()));
        out
    }

    /// Lays out the case's seeded files and folders (`input.seed`).
    fn seed(profile: &Profile, input: &Value) {
        for entry in input["seed"].as_array().unwrap() {
            let path = PathBuf::from(profile.expand(entry["path"].as_str().unwrap()));
            if entry["dir"] == true {
                std::fs::create_dir_all(&path).unwrap();
                continue;
            }
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(&path, entry["text"].as_str().unwrap()).unwrap();
            if let Some(mode) = entry["mode"].as_str() {
                let mode = u32::from_str_radix(mode, 8).unwrap();
                std::fs::set_permissions(&path, std::fs::Permissions::from_mode(mode)).unwrap();
            }
        }
    }

    /// Makes `wine` exist as its type requires when the case says it is valid, with the library folders the TS
    /// oracle's fake wines carried (a wine with a missing library folder logs an error the goldens do not hold).
    ///
    /// Everything made is recorded in `laid_out` (HOME-relative, with its parent folders) so the tree
    /// comparison can leave it out.
    fn lay_out_wine(profile: &Profile, wine: &Value, valid: bool, laid_out: &mut BTreeSet<String>) {
        let mut note = |path: &Path| {
            for ancestor in path.ancestors() {
                if let Ok(rel) = ancestor.strip_prefix(&profile.root) {
                    if !rel.as_os_str().is_empty() {
                        laid_out.insert(rel.to_string_lossy().into_owned());
                    }
                }
            }
        };
        for key in ["lib", "lib32"] {
            if let Some(dir) = wine[key].as_str() {
                let dir = PathBuf::from(profile.expand(dir));
                std::fs::create_dir_all(&dir).unwrap();
                note(&dir);
            }
        }
        if !valid {
            return;
        }
        let mut files = vec![wine["bin"].as_str().unwrap()];
        if wine["type"] == "wine" {
            files.extend(wine["wineserver"].as_str());
        }
        for file in files {
            let path = PathBuf::from(profile.expand(file));
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(&path, "").unwrap();
            std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
            note(&path);
        }
    }

    /// The scripted runner of a case: every spawn the TS recorded in its begin half, answered with the result
    /// the TS scripted. The base environment is empty, so a spawn's `envDiff.set` is its whole environment.
    fn scripted(profile: &Profile, spawns: &[&Value]) -> ScriptedSpecRunner {
        let mut runner = ScriptedSpecRunner::new(Vec::new());
        for spawn in spawns {
            let result = &spawn["result"];
            let output = match result["error"].as_str() {
                Some(reason) => SpecOutput {
                    code: None,
                    stderr: reason.to_string(),
                    ..SpecOutput::default()
                },
                None => SpecOutput {
                    code: result["code"].as_i64().map(|c| c as i32),
                    stdout: profile.expand(result["stdout"].as_str().unwrap_or_default()),
                    stderr: profile.expand(result["stderr"].as_str().unwrap_or_default()),
                    ..SpecOutput::default()
                },
            };
            let argv: Vec<String> = spawn["argv"]
                .as_array()
                .unwrap()
                .iter()
                .map(|arg| profile.expand(arg.as_str().unwrap()))
                .collect();
            let argv: Vec<&str> = argv.iter().map(String::as_str).collect();
            runner = runner.on(
                &profile.expand(spawn["program"].as_str().unwrap()),
                &argv,
                output,
            );
        }
        runner
    }

    /// The call site a Rust spawn belongs to: the bottle query is the `whoami`, the GOG dummy's two commands are
    /// the `winepath` and the `sc create`, everything else is the prefix creation (wineboot, umu's createprefix,
    /// the wineserver wait).
    fn site_of(spawn: &RecordedSpawn) -> &'static str {
        if spawn.argv.iter().any(|arg| arg == "whoami") {
            "prepare_wine.crossover_bottle_folder"
        } else if spawn.argv.iter().any(|arg| arg == "winepath") {
            "prepare_wine.galaxy_winepath"
        } else if spawn
            .argv
            .windows(2)
            .any(|pair| pair[0] == "sc" && pair[1] == "create")
        {
            "prepare_wine.galaxy_sc_create"
        } else {
            "prepare_wine.verify_prefix"
        }
    }

    /// The golden spawn reduced to the fields the Rust runner has (`options.timeoutMs` is the time limit).
    fn golden_wine_spawn(spawn: &Value) -> Value {
        let mut result = Map::new();
        for key in ["code", "stdout", "stderr", "error"] {
            if !spawn["result"][key].is_null() || key == "code" {
                result.insert(key.to_string(), spawn["result"][key].clone());
            }
        }
        json!({
            "callSite": spawn["callSite"],
            "program": spawn["program"],
            "argv": spawn["argv"],
            "timeoutMs": spawn["options"]["timeoutMs"],
            "envDiff": spawn["envDiff"],
            "cwd": spawn["cwd"],
            "result": Value::Object(result),
            "class": spawn["class"],
        })
    }

    /// What a golden trace entry is, in the replay's own vocabulary.
    struct Expected {
        calls: Vec<Value>,
        log: Vec<Value>,
        spawns: Vec<Value>,
        app_lines: Vec<(String, String)>,
        prefix_line: Option<String>,
        ui: Vec<Value>,
    }

    fn expected_of(begin: &Value, used: &mut Used) -> Result<Expected, String> {
        let trace = begin["trace"].as_array().unwrap();
        // The requests up to and including the winetricks list are the step's own; the `wine_valid` ones after
        // it were asked from inside `verifyWinePrefix` and the wine command, which run in process now.
        let winetricks_at = trace
            .iter()
            .position(|e| e["channel"] == "wine_winetricks_list_installed");
        let mut want = Expected {
            calls: Vec::new(),
            log: Vec::new(),
            spawns: Vec::new(),
            app_lines: Vec::new(),
            prefix_line: None,
            ui: Vec::new(),
        };
        for (at, entry) in trace.iter().enumerate() {
            match entry["kind"].as_str().unwrap() {
                "rust" => {
                    if winetricks_at.is_some_and(|w| at > w) {
                        if entry["channel"] != "wine_valid" {
                            return Err(format!("a request after the winetricks list: {entry}"));
                        }
                        used.0.insert("in-process-wine-valid");
                    } else {
                        want.calls.push(json!({
                            "kind": "rust",
                            "channel": entry["channel"],
                            "args": entry["args"],
                        }));
                    }
                }
                "hook" => {
                    if entry["member"] != "isOverlayEnabled" {
                        return Err(format!("a hook this half does not call: {entry}"));
                    }
                }
                "log" => {
                    let parts = &entry["parts"];
                    if parts[0]
                        .as_str()
                        .is_some_and(|text| text.starts_with("EOS Overlay:"))
                    {
                        used.0.insert("eos-overlay-slot");
                        want.log.push(json!({ "slot": "eosOverlay" }));
                    } else {
                        want.log
                            .push(json!({ "level": entry["level"], "parts": parts }));
                    }
                }
                "spawn" => want.spawns.push(golden_wine_spawn(entry)),
                "backend-log" => {
                    let text = entry["text"].as_str().unwrap();
                    if text.starts_with("Created/Updated Wineprefix at ") {
                        used.0.insert("adapter-writes-prefix-line");
                        // A CrossOver launch's recorded line names the stored prefix, which CrossOver never
                        // uses; Rust's reply names the bottle folder (quick 261206-dgv).
                        want.prefix_line = Some(match recorded_bottle_line(begin) {
                            Some(line) => {
                                used.0.insert(CROSSOVER_BOTTLE_LINE_DELTA);
                                line
                            }
                            None => text.to_string(),
                        });
                    } else if text.starts_with("Wine command failed to run:") {
                        used.0.insert("wine-spawn-failure-line");
                    } else {
                        want.app_lines.push((
                            entry["level"].as_str().unwrap().to_string(),
                            text.to_string(),
                        ));
                    }
                }
                "app-state" => {
                    if entry["member"] != "raiseMainWindowForInAppDialog" {
                        return Err(format!(
                            "an app-state call this half does not make: {entry}"
                        ));
                    }
                    want.ui.push(json!("raise"));
                }
                "frontend" => {
                    if entry["channel"] != "showDialog" {
                        return Err(format!("a frontend push this half does not make: {entry}"));
                    }
                    let args = &entry["args"];
                    if !args[4].is_null() {
                        return Err(format!("a dialog with an acknowledgement id: {entry}"));
                    }
                    want.ui
                        .push(json!({ "dialog": [args[0], args[1], args[2]] }));
                }
                other => {
                    return Err(format!(
                        "a trace entry kind this replay does not handle: {other}"
                    ))
                }
            }
        }
        Ok(want)
    }

    /// `profile.expand` of a string value, or `null` for anything else.
    fn profile_expand_opt(profile: &Profile, value: &Value) -> Value {
        value
            .as_str()
            .map_or(Value::Null, |text| json!(profile.expand(text)))
    }

    /// A known-fix env line with its tier-1 items sorted (`tier1-env-line-key-order`); any other text is
    /// returned unchanged. The line is `[<label>: ]known-fix env applied: K=v (tier-1); ...; K=v (overlay)`.
    fn sorted_tier1(text: &str) -> String {
        const MARK: &str = "known-fix env applied: ";
        let Some(at) = text.find(MARK) else {
            return text.to_string();
        };
        let (head, items) = text.split_at(at + MARK.len());
        let (mut tier1, rest): (Vec<&str>, Vec<&str>) = items
            .split("; ")
            .partition(|item| item.ends_with(" (tier-1)"));
        tier1.sort_unstable();
        let joined: Vec<&str> = tier1.into_iter().chain(rest).collect();
        format!("{head}{}", joined.join("; "))
    }

    /// What the finish half's golden trace holds, in the replay's own vocabulary.
    struct FinishExpected {
        calls: Vec<Value>,
        status: Vec<Value>,
        spawns: Vec<Value>,
        app_lines: Vec<(String, String)>,
        log: Vec<Value>,
    }

    /// The fixed-text twin of a TS app-log line: the line Rust writes where the TS wrote one that carried a
    /// path, the transport's own output or a rejection's `Error: ...` text (T-88.1-12), and the delta that names
    /// the difference. `None` for a line that is the same on both sides.
    fn fixed_text_twin(text: &str) -> Option<(&'static str, String)> {
        // `<label>: known-fix registry step failed: Error: <text>; launching without it` and the overlay's.
        if text.contains(": Error: ") && text.ends_with("; launching without it") {
            let cut = text.find(": Error: ").unwrap();
            return Some((
                "settle-warning-fixed-text",
                format!("{}; launching without it", &text[..cut]),
            ));
        }
        if let Some(rest) =
            text.strip_prefix("Engine: the launch deadline could not be armed: Error: ")
        {
            let _ = rest;
            return Some((
                "settle-warning-fixed-text",
                "Engine: the launch deadline could not be armed".to_string(),
            ));
        }
        None
    }

    /// The finish half's expected effects. `reply` is the begin step's answer (the hook of the store setup is
    /// the adapter's, and runs exactly when the prefix was updated).
    fn finish_expected_of(
        finish: &Value,
        reply: &gamelib_launch::prepare::wine_begin::PrepareWineBeginReply,
        used: &mut Used,
    ) -> Result<FinishExpected, String> {
        let mut want = FinishExpected {
            calls: Vec::new(),
            status: Vec::new(),
            spawns: Vec::new(),
            app_lines: Vec::new(),
            log: Vec::new(),
        };
        let (mut sent, mut emitted) = (0usize, 0usize);
        let mut hooks = 0usize;
        let trace = finish["trace"].as_array().unwrap();
        let mut skip_next = false;
        for (index, entry) in trace.iter().enumerate() {
            // The second line of a recorded Galaxy skip pair, already compared as the one warning.
            if std::mem::take(&mut skip_next) {
                continue;
            }
            match entry["kind"].as_str().unwrap() {
                "hook" => {
                    if entry["member"] != "prepareLaunch" {
                        return Err(format!("a hook this half does not call: {entry}"));
                    }
                    hooks += 1;
                }
                "frontend" => {
                    if entry["channel"] != "gameStatusUpdate" {
                        return Err(format!("a frontend push this half does not make: {entry}"));
                    }
                    match entry["via"].as_str() {
                        Some("send") => {
                            sent += 1;
                            want.status.push(entry["args"][0].clone());
                        }
                        Some("emit") => {
                            emitted += 1;
                            used.0.insert("game-status-bus-emit");
                        }
                        other => return Err(format!("a push via {other:?}")),
                    }
                }
                "rust" => {
                    if entry["channel"] == "wine_valid" {
                        used.0.insert("in-process-wine-valid");
                    } else {
                        want.calls.push(json!({
                            "kind": "rust",
                            "channel": entry["channel"],
                            "args": entry["args"],
                        }));
                    }
                }
                "online-monitor" => {
                    used.0.insert("online-monitor-observation");
                }
                "spawn" => want.spawns.push(golden_wine_spawn(entry)),
                "backend-log" => {
                    if is_galaxy_skip_pair(entry, trace.get(index + 1)) {
                        used.0.insert(GALAXY_DUMMY_SKIP_DELTA);
                        want.app_lines
                            .push(("warning".to_string(), GALAXY_DUMMY_SKIPPED.to_string()));
                        skip_next = true;
                        continue;
                    }
                    let text = entry["text"].as_str().unwrap();
                    let text = match fixed_text_twin(text) {
                        Some((delta, twin)) => {
                            used.0.insert(delta);
                            twin
                        }
                        None => text.to_string(),
                    };
                    let sorted = sorted_tier1(&text);
                    if sorted != text {
                        used.0.insert("tier1-env-line-key-order");
                    }
                    want.app_lines
                        .push((entry["level"].as_str().unwrap().to_string(), sorted));
                }
                "log" => want.log.push(json!({
                    "level": entry["level"],
                    "parts": entry["parts"].as_array().unwrap().iter().map(|part| {
                        json!(sorted_tier1(part.as_str().unwrap()))
                    }).collect::<Vec<_>>(),
                })),
                other => {
                    return Err(format!(
                        "a trace entry kind this replay does not handle: {other}"
                    ))
                }
            }
        }
        if sent != emitted {
            return Err(format!("{sent} status pushes but {emitted} bus emits"));
        }
        // The store-setup hook runs between the halves exactly when the prefix was updated, unless the runner
        // defines none (a sideload game has no hook): the replay proves the adapter's cue is right.
        if hooks > 1 || (hooks == 1 && !reply.prefix_updated) {
            return Err(format!(
                "{hooks} store-setup hooks with prefixUpdated {}",
                reply.prefix_updated
            ));
        }
        Ok(want)
    }

    fn replay_wine_case(case: &Value, used: &mut Used) -> Result<(), String> {
        let id = case["id"].as_str().unwrap();
        let dir = wine_dir().join("expected").join(id);
        let input = read_json(&dir.join("input.json"));
        let begin = read_json(&dir.join("begin.json"));
        // A game-wine-invalid case is replayed as the early exit Rust's step now makes (quick 261205-0ya).
        let game_wine_invalid = is_game_wine_invalid_case(&begin);
        let begin = if game_wine_invalid {
            used.0.insert(GAME_WINE_INVALID_DELTA);
            game_wine_invalid_begin_of(&begin)
        } else {
            begin
        };
        let platform = platform_of(input["os"].as_str().unwrap()).expect("a known OS");
        let want = expected_of(&begin, used).map_err(|e| format!("{id}: {e}"))?;
        let trace = begin["trace"].as_array().unwrap();

        let home = FakeHome::new("launch-wine-");
        let profile = Profile::of(&home);
        seed(&profile, &input);

        // The engine overlay's answer is the first request's reply; the wines the case lays out are the
        // game's stored one, the overlay's and the global default.
        let launch_request = trace
            .iter()
            .find(|e| e["channel"] == "engine_launch_settings_get")
            .ok_or_else(|| format!("{id}: no launch settings request"))?;
        let effective = profile.expand_value(&launch_request["reply"]);
        let stored = profile.expand_value(&input["storedSettings"]);
        let default_wine = profile.expand_value(&input["defaultWine"]);
        let mut laid_out = BTreeSet::new();
        for wine in [
            &stored["wineVersion"],
            &effective["wineVersion"],
            &default_wine,
        ] {
            let valid = input["wineValid"][wine["name"].as_str().unwrap()]
                .as_bool()
                .unwrap_or(false);
            lay_out_wine(&profile, wine, valid, &mut laid_out);
        }

        let finish = if begin["split"] == "none" {
            Value::Null
        } else {
            read_json(&dir.join("finish.json"))
        };
        let finish_trace: Vec<Value> = finish["trace"].as_array().cloned().unwrap_or_default();
        let spawns: Vec<&Value> = trace
            .iter()
            .chain(finish_trace.iter())
            .filter(|e| e["kind"] == "spawn")
            .collect();
        let scripted_runner = Arc::new(scripted(&profile, &spawns));
        let proc = Arc::new(PrefixMakingRunner {
            inner: scripted_runner.clone(),
            prefix: PathBuf::from(effective["winePrefix"].as_str().unwrap_or_default()),
            kind: effective["wineVersion"]["type"]
                .as_str()
                .unwrap_or_default()
                .to_string(),
            installed_dummy: (case["spec"]["dummy"] == "present").then(|| {
                PathBuf::from(profile.expand(input["spawns"]["dummyDest"].as_str().unwrap()))
            }),
        });
        let rig = Rig::with_proc(
            home,
            platform,
            None,
            input["online"].as_bool().unwrap(),
            scripted_runner.clone(),
            proc,
        );

        // The host: the fake HOME's variables, the pinned PATH, and on a Mac the Darwin release a toolkit needs.
        let umu = input["umu"] == true;
        let mut host: WineHost = rig
            .profile
            .host(&json!({
                "steamDeckGameMode": false, "flatpak": false, "flatpakRuntimeVersion": "",
            }))
            .wine;
        if umu {
            let path = host.env.vars().get("PATH").cloned().unwrap_or_default();
            let mut vars: BTreeMap<String, String> = host.env.vars().clone();
            vars.insert(
                "PATH".into(),
                format!("{}/bin:{path}", rig.profile.root.to_string_lossy()),
            );
            host.env = serde_json::from_value(json!(vars)).unwrap();
        }
        if platform == Platform::Mac {
            host.darwin_release = Some(DARWIN_RELEASE.to_string());
        }

        let mut deps = ScriptedPrepareDeps::new(&rig.ctx, &host);
        deps.launch_settings_reply = Some(effective.clone());
        deps.wine_validity = input["wineValid"]
            .as_object()
            .unwrap()
            .iter()
            .map(|(name, valid)| (name.clone(), valid.as_bool().unwrap()))
            .collect();
        deps.default_wine = serde_json::from_value::<WineInstallation>(default_wine).ok();
        deps.winetricks = trace
            .iter()
            .find(|e| e["channel"] == "wine_winetricks_list_installed")
            .map(|e| {
                e["reply"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|line| line.as_str().unwrap().to_string())
                    .collect()
            })
            .unwrap_or_default();
        // What the TS scripted for the finish half's requests, answered in order.
        for entry in &finish_trace {
            let rejection = entry["rejects"].as_str().map(str::to_string);
            let reply = rig.profile.expand_value(&entry["reply"]);
            match entry["channel"].as_str() {
                Some("knownfix_apply_profile_registry") => {
                    deps.registry_reply = rejection.map_or(Ok(()), Err);
                }
                Some("knownfix_profile_overlay_env") => {
                    deps.overlay_reply = match rejection {
                        Some(reason) => Err(reason),
                        None => Ok(reply
                            .as_object()
                            .unwrap()
                            .iter()
                            .map(|(key, value)| (key.clone(), value.as_str().unwrap().to_string()))
                            .collect()),
                    };
                }
                Some("wine_dxvk_install_remove") => {
                    deps.dxvk_reply = match rejection {
                        Some(reason) => Err(reason),
                        None => Ok(reply.as_bool().unwrap()),
                    };
                }
                Some("wine_winetricks_install") => deps.winetricks_replies.push(
                    reply
                        .as_array()
                        .unwrap()
                        .iter()
                        .map(|outcome| outcome.as_str().unwrap().to_string())
                        .collect(),
                ),
                Some("engine_resolve_tool_settings") => {
                    deps.tool_settings_replies
                        .push(match reply["kind"].as_str() {
                            Some("stored") => ToolSettingsResult::Stored {
                                settings: reply["settings"].clone(),
                            },
                            Some("engine") => ToolSettingsResult::Engine {
                                key: reply["key"].as_str().unwrap_or_default().to_string(),
                                settings: reply["settings"].clone(),
                            },
                            other => panic!("{id}: a tool-settings answer of kind {other:?}"),
                        });
                }
                Some("engine_launch_arm_deadline") => {
                    deps.deadline_reply = rejection.map_or(Ok(()), Err);
                }
                Some("wine_runtime_is_installed") => {
                    deps.runtimes_installed.insert(
                        entry["args"][0].as_str().unwrap().to_string(),
                        reply.as_bool().unwrap(),
                    );
                }
                Some("wine_runtime_download") => {
                    deps.download_answer = reply.as_bool().unwrap();
                }
                _ => {}
            }
        }

        let info = &input["gameInfo"];
        let args: PrepareWineBeginArgs = serde_json::from_value(json!({
            "runner": input["runner"],
            "appName": input["appName"],
            "title": info["title"],
            "canRunOffline": info["canRunOffline"].as_bool().unwrap_or(false),
            "folderName": info["folder_name"],
            "storedSettings": stored,
        }))
        .map_err(|e| format!("{id}: the case's arguments: {e}"))?;

        let reply = runtime()
            .block_on(prepare_wine_begin(&rig.ctx, &deps, args, &host))
            .map_err(|e| format!("{id}: the step failed: {e}"))?;

        // The reply.
        if reply.prefix_updated != begin["prefixUpdated"].as_bool().unwrap() {
            return Err(format!(
                "{id}: prefixUpdated want {} got {}",
                begin["prefixUpdated"], reply.prefix_updated
            ));
        }
        let result = if game_wine_invalid {
            json!({ "success": false })
        } else {
            read_json(&dir.join("result.json"))
        };
        if begin["split"] == "none" {
            // An early exit: the whole step is this half, so the TS reply is this half's.
            let want_reason = result["failureReason"].as_str().map(str::to_string);
            if result["success"] != false || reply.success || reply.failure_reason != want_reason {
                return Err(format!(
                    "{id}: an early exit want {result} got success {} reason {:?}",
                    reply.success, reply.failure_reason
                ));
            }
        } else if !reply.success || reply.failure_reason.is_some() {
            return Err(format!("{id}: the step stopped: {reply:?}"));
        }
        if reply.success && reply.settings.as_ref() != Some(&effective) {
            return Err(format!(
                "{id}: the settings handed to the finish step differ: {:?}",
                reply.settings
            ));
        }
        let got_log = serde_json::to_value(&reply.log).unwrap();
        if Value::Array(want.log.clone()) != rig.profile.normalise(&got_log) {
            return Err(format!(
                "{id}: log want {} got {got_log}",
                Value::Array(want.log)
            ));
        }
        // The app-log line the adapter writes: there exactly when the prefix was updated, from the folder the
        // reply names (the CrossOver bottle on a CrossOver launch, quick 261206-dgv).
        if reply.updated_folder.is_some() != reply.prefix_updated {
            return Err(format!(
                "{id}: the reply names a folder {:?} with prefixUpdated {}",
                reply.updated_folder, reply.prefix_updated
            ));
        }
        let want_prefix_line = reply.updated_folder.as_ref().map(|folder| {
            let path = rig.profile.normalise_text(&folder.path);
            match &folder.crossover_bottle {
                None => format!("Created/Updated Wineprefix at {path}"),
                Some(bottle) => format!("Updated CrossOver bottle \"{bottle}\" at {path}"),
            }
        });
        if want_prefix_line != want.prefix_line {
            return Err(format!(
                "{id}: the prefix line want {:?} got {want_prefix_line:?}",
                want.prefix_line
            ));
        }

        // The in-process calls.
        let got_calls: Vec<Value> = deps
            .calls()
            .iter()
            .map(|call| rig.profile.normalise(&call.to_request()))
            .collect();
        if want.calls != got_calls {
            return Err(format!(
                "{id}: calls want {}\n got {}",
                Value::Array(want.calls),
                Value::Array(got_calls)
            ));
        }

        // The spawns.
        let got_spawns: Vec<Value> = scripted_runner
            .spawns()
            .iter()
            .map(|spawn| {
                let mut value = rig
                    .profile
                    .normalise(&spawn_value_at(spawn, site_of(spawn)));
                if umu {
                    // The rig's `<HOME>/bin` on the PATH, taken off again (see the module header).
                    if let Some(path) = value["envDiff"]["set"]["PATH"].as_str() {
                        if let Some(rest) = path.strip_prefix("<HOME>/bin:") {
                            value["envDiff"]["set"]["PATH"] = json!(rest);
                        }
                    }
                }
                value
            })
            .collect();
        if want.spawns != got_spawns {
            return Err(format!(
                "{id}: spawns want {}\n got {}",
                Value::Array(want.spawns),
                Value::Array(got_spawns)
            ));
        }
        if !scripted_runner.unscripted().is_empty() {
            return Err(format!(
                "{id}: an unscripted spawn: {:?}",
                scripted_runner.unscripted()
            ));
        }

        // The dialog and the window raise.
        let mut got_ui: Vec<Value> = Vec::new();
        for event in rig.ui.events() {
            match event {
                UiEvent::RaiseMainWindow => got_ui.push(json!("raise")),
                UiEvent::ShowDialog {
                    title,
                    body,
                    kind,
                    ack_id,
                } => {
                    if !ack_id.is_empty() {
                        return Err(format!(
                            "{id}: a dialog with an acknowledgement id {ack_id}"
                        ));
                    }
                    used.0.insert("dialog-without-ack-id");
                    got_ui.push(json!({ "dialog": [title, body, kind] }));
                }
                other => return Err(format!("{id}: an unexpected UI call {other:?}")),
            }
        }
        if want.ui != got_ui {
            return Err(format!(
                "{id}: UI want {} got {}",
                Value::Array(want.ui),
                Value::Array(got_ui)
            ));
        }

        // The app's own log lines.
        let got_lines: Vec<(String, String)> = rig
            .log
            .lines()
            .into_iter()
            .map(|(level, text)| {
                let level = if level == "warn" { "warning" } else { level };
                (level.to_string(), rig.profile.normalise_text(&text))
            })
            .collect();
        if want.app_lines != got_lines {
            return Err(format!(
                "{id}: app log want {:?} got {got_lines:?}",
                want.app_lines
            ));
        }

        // The finish half, over the tree the begin half left (the early exits end inside the begin half).
        let begin_calls = deps.calls().len();
        let begin_spawns = scripted_runner.spawns().len();
        let begin_lines = got_lines.len();
        if begin["split"] != "none" {
            let finish_args = PrepareWineFinishArgs::deserialize(json!({
                "runner": input["runner"],
                "appName": input["appName"],
                "title": info["title"],
                "installPath": profile_expand_opt(&rig.profile, &info["install"]["install_path"]),
                "folderName": info["folder_name"],
                "settings": reply.settings,
                "storedSettings": stored,
                "prefixUpdated": reply.prefix_updated,
                "mergesTier1Env": input["opts"]["mergesTier1Env"],
                "isGog": input["runner"] == "gog",
                "cometSupport": input["experimentalFeatures"]["cometSupport"],
            }))
            .map_err(|e| format!("{id}: the finish arguments: {e}"))?;
            let tools = ToolsHost {
                public_dir: Some(rig.profile.root.join("public")),
                online: input["online"].as_bool().unwrap(),
                wine: host.clone(),
            };
            let result = read_json(&dir.join("result.json"));
            let want =
                finish_expected_of(&finish, &reply, used).map_err(|e| format!("{id}: {e}"))?;
            let done = runtime()
                .block_on(prepare_wine_finish(&rig.ctx, &deps, finish_args, &tools))
                .map_err(|e| format!("{id}: the finish step failed: {e}"))?;

            if !done.success
                || rig.profile.normalise(&json!(done.env_vars)) != result["envVars"]
                || rig.profile.normalise(&json!(done.known_fix_env)) != result["knownFixEnv"]
            {
                return Err(format!(
                    "{id}: finish reply want {result} got envVars {} knownFixEnv {}",
                    rig.profile.normalise(&json!(done.env_vars)),
                    rig.profile.normalise(&json!(done.known_fix_env))
                ));
            }
            let mut got_log = rig
                .profile
                .normalise(&serde_json::to_value(&done.log).unwrap());
            for line in got_log.as_array_mut().unwrap() {
                let part = sorted_tier1(line["parts"][0].as_str().unwrap());
                line["parts"][0] = json!(part);
            }
            if Value::Array(want.log.clone()) != got_log {
                return Err(format!(
                    "{id}: finish log want {} got {got_log}",
                    Value::Array(want.log)
                ));
            }
            let got_calls: Vec<Value> = deps.calls()[begin_calls..]
                .iter()
                .map(|call| rig.profile.normalise(&call.to_request()))
                .collect();
            if want.calls != got_calls {
                return Err(format!(
                    "{id}: finish calls want {}\n got {}",
                    Value::Array(want.calls),
                    Value::Array(got_calls)
                ));
            }
            let got_status: Vec<Value> = rig
                .emitter
                .pushed()
                .into_iter()
                .map(|(channel, args)| {
                    assert_eq!(channel, "gameStatusUpdate", "{id}: a push on {channel}");
                    rig.profile.normalise(&args[0])
                })
                .collect();
            if want.status != got_status {
                return Err(format!(
                    "{id}: status pushes want {} got {}",
                    Value::Array(want.status),
                    Value::Array(got_status)
                ));
            }
            let got_spawns: Vec<Value> = scripted_runner.spawns()[begin_spawns..]
                .iter()
                .map(|spawn| {
                    let mut value = rig
                        .profile
                        .normalise(&spawn_value_at(spawn, site_of(spawn)));
                    if umu {
                        if let Some(path) = value["envDiff"]["set"]["PATH"].as_str() {
                            if let Some(rest) = path.strip_prefix("<HOME>/bin:") {
                                value["envDiff"]["set"]["PATH"] = json!(rest);
                            }
                        }
                    }
                    value
                })
                .collect();
            if want.spawns != got_spawns {
                return Err(format!(
                    "{id}: finish spawns want {}\n got {}",
                    Value::Array(want.spawns),
                    Value::Array(got_spawns)
                ));
            }
            if !scripted_runner.unscripted().is_empty() {
                return Err(format!(
                    "{id}: an unscripted spawn: {:?}",
                    scripted_runner.unscripted()
                ));
            }
            let got_lines: Vec<(String, String)> = rig
                .log
                .lines()
                .into_iter()
                .skip(begin_lines)
                .map(|(level, text)| {
                    let level = if level == "warn" { "warning" } else { level };
                    (
                        level.to_string(),
                        sorted_tier1(&rig.profile.normalise_text(&text)),
                    )
                })
                .collect();
            if want.app_lines != got_lines {
                return Err(format!(
                    "{id}: finish app log want {:?} got {got_lines:?}",
                    want.app_lines
                ));
            }
            used.0.insert("finish-half-replayed");
        }

        // The tree afterwards: the whole run's.
        let got_tree = tree_of(&rig.profile, &laid_out);
        let want_tree: Vec<Value> = if game_wine_invalid {
            seed_tree_of(&input)
        } else {
            read_json(&dir.join("tree.json"))
                .as_array()
                .unwrap()
                .clone()
        };
        if want_tree != got_tree {
            let missing: Vec<&Value> = want_tree.iter().filter(|e| !got_tree.contains(e)).collect();
            let extra: Vec<&Value> = got_tree.iter().filter(|e| !want_tree.contains(e)).collect();
            return Err(format!("{id}: tree missing {missing:?} extra {extra:?}"));
        }
        // The missing-bottle case, named: the window raise and one `ERROR` dialog, and no `installed_games`.
        if id == "named-crossover-bottle-missing" {
            let dialogs: Vec<&Value> = got_ui.iter().filter(|e| e["dialog"].is_array()).collect();
            if dialogs.len() != 1
                || dialogs[0]["dialog"][2] != "ERROR"
                || got_tree
                    .iter()
                    .any(|e| e["path"].as_str().unwrap().ends_with("/installed_games"))
            {
                return Err(format!(
                    "{id}: want one ERROR dialog and no installed_games, got {got_ui:?}"
                ));
            }
            used.0.insert("named-bottle-missing-case");
        }
        Ok(())
    }

    #[test]
    fn every_golden_prepare_wine_case_replays_both_halves() {
        let cases = read_json(&wine_dir().join("cases.json"));
        let cases = cases.as_array().expect("cases.json is an array");
        check_floor("golden prepare_wine", cases.len(), PREPARE_WINE_FLOOR).unwrap();
        let manifest = read_json(&wine_dir().join("MANIFEST.json"));
        assert_eq!(
            manifest["count"].as_u64().unwrap() as usize,
            cases.len(),
            "MANIFEST count"
        );
        assert!(
            manifest["floor"].as_u64().unwrap() as usize <= PREPARE_WINE_FLOOR,
            "the MANIFEST floor is above the one this file holds"
        );

        let mut failures = Vec::new();
        let mut used = Used::default();
        let mut compared = 0usize;
        let mut linux = 0usize;
        let mut mac = 0usize;
        let mut finish_halves = 0usize;
        let mut game_wine_invalid = 0usize;
        let mut bottle_lines = 0usize;
        for case in cases {
            let case_dir = wine_dir()
                .join("expected")
                .join(case["id"].as_str().unwrap());
            let os = read_json(&case_dir.join("input.json"))["os"].clone();
            linux += usize::from(os == "linux");
            mac += usize::from(os == "mac");
            // An early exit (neither wine valid, the game's wine invalid, the bottle missing) ends inside the
            // begin half.
            let mut begin = read_json(&case_dir.join("begin.json"));
            if is_game_wine_invalid_case(&begin) {
                game_wine_invalid += 1;
                begin = game_wine_invalid_begin_of(&begin);
            }
            bottle_lines += usize::from(recorded_bottle_line(&begin).is_some());
            finish_halves += usize::from(begin["split"] != "none");
            compared += 1;
            if let Err(problem) = replay_wine_case(case, &mut used) {
                failures.push(problem);
            }
        }
        println!(
            "golden prepare_wine: compared {compared} (linux {linux}, mac {mac}) of {} floor {PREPARE_WINE_FLOOR}; both halves replayed in {finish_halves} (floor {FINISH_HALVES_FLOOR})",
            cases.len()
        );
        assert!(
            finish_halves >= FINISH_HALVES_FLOOR,
            "{finish_halves} finish halves are below the floor {FINISH_HALVES_FLOOR}"
        );
        assert_eq!(
            game_wine_invalid,
            GAME_WINE_INVALID_CASES.len(),
            "the game-wine-invalid cases derived"
        );
        assert_eq!(
            bottle_lines, CROSSOVER_BOTTLE_LINE_CASES,
            "the CrossOver bottle-line cases swapped"
        );
        assert!(
            failures.is_empty(),
            "{} case(s) differ:\n{}",
            failures.len(),
            failures
                .iter()
                .take(8)
                .cloned()
                .collect::<Vec<_>>()
                .join("\n")
        );
        assert_eq!(compared, cases.len());
        assert!(
            linux > 0 && mac > 0,
            "both Linux and Mac cases are replayed"
        );
        for delta in DELTAS {
            assert!(
                used.0.contains(delta),
                "the delta {delta} was never used by a case"
            );
        }
        assert!(
            used.0.contains("named-bottle-missing-case"),
            "the missing-CrossOver-bottle case was not replayed"
        );
        assert!(
            used.0.contains("finish-half-replayed"),
            "no finish half was replayed"
        );
    }

    #[test]
    fn an_empty_wine_case_list_is_below_the_floor() {
        assert!(check_floor("golden prepare_wine", 0, PREPARE_WINE_FLOOR).is_err());
        assert!(check_floor(
            "golden prepare_wine",
            PREPARE_WINE_FLOOR,
            PREPARE_WINE_FLOOR
        )
        .is_ok());
    }
}

/// The recorded delta of the finish half's GOG dummy skip: `deltas.json` names it with a reason that opens with
/// the quick id, and the recorded finish traces hold exactly the pairs the replay swaps for the one warning, with
/// no lone line of either kind. Reads the recordings and never the op, so it runs on every platform.
#[test]
fn the_prepare_wine_deltas_file_records_the_galaxy_dummy_skip() {
    let deltas = read_json(&fixtures().join("golden/prepare_wine/deltas.json"));
    let deltas = deltas.as_object().expect("deltas.json is an object");
    assert_eq!(
        deltas.keys().map(String::as_str).collect::<BTreeSet<_>>(),
        BTreeSet::from([
            GALAXY_DUMMY_SKIP_DELTA,
            GAME_WINE_INVALID_DELTA,
            CROSSOVER_BOTTLE_LINE_DELTA
        ])
    );
    let reason = deltas[GALAXY_DUMMY_SKIP_DELTA]
        .as_str()
        .expect("the reason is a string");
    assert!(reason.starts_with("quick 261128-a20:"), "{reason}");
    assert!(reason.contains(GALAXY_DUMMY_SKIPPED), "{reason}");
    assert!(!reason.contains("<HOME>"), "{reason}");

    let (mut pairs, mut lines) = (0usize, 0usize);
    let mut cases = std::fs::read_dir(fixtures().join("golden/prepare_wine/expected"))
        .expect("the prepare_wine expected directory")
        .map(|entry| entry.unwrap().path().join("finish.json"))
        .filter(|path| path.exists())
        .collect::<Vec<_>>();
    cases.sort();
    for path in cases {
        let finish = read_json(&path);
        let trace = finish["trace"].as_array().expect("a trace");
        for (index, entry) in trace.iter().enumerate() {
            let text = entry["text"].as_str().unwrap_or_default();
            if entry["kind"] == "backend-log"
                && (text.starts_with(RECORDED_WINEPATH_LINE)
                    || text.starts_with(RECORDED_DUMMY_FAILURE))
            {
                lines += 1;
            }
            if is_galaxy_skip_pair(entry, trace.get(index + 1)) {
                pairs += 1;
            }
        }
    }
    assert_eq!(pairs, GALAXY_DUMMY_SKIP_CASES);
    assert_eq!(lines, 2 * GALAXY_DUMMY_SKIP_CASES, "a lone line exists");
}

/// The derivation of the game-wine-invalid cases (quick 261205-0ya), checked against the recordings: the trace
/// signature selects exactly the cases the inputs name, the derived begin half has the shape of the recorded
/// both-invalid one, the seed rule equals every recorded both-invalid tree, and the derived counts are the replay's.
/// Reads the recordings and never the op, so it runs on every platform.
#[test]
fn the_game_wine_invalid_cases_derive_the_both_invalid_outcome() {
    let expected = fixtures().join("golden/prepare_wine/expected");
    let mut ids: Vec<String> = std::fs::read_dir(&expected)
        .expect("the prepare_wine expected directory")
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    ids.sort();
    let model_dir = expected.join("named-both-wines-invalid");
    let model = read_json(&model_dir.join("begin.json"));
    let model_trace = model["trace"].as_array().expect("a trace");

    // (3) The both-invalid result is the bare failure the derived cases answer.
    assert_eq!(
        read_json(&model_dir.join("result.json")),
        json!({ "success": false })
    );

    let (mut derived, mut by_rule) = (Vec::new(), Vec::new());
    let (mut both_invalid, mut finish_halves, mut early) = (0usize, 0usize, 0usize);
    let (mut galaxy_derived, mut galaxy_replayed) = (Vec::new(), 0usize);
    for id in &ids {
        let dir = expected.join(id);
        let input = read_json(&dir.join("input.json"));
        let recorded = read_json(&dir.join("begin.json"));
        let valid =
            |wine: &Value| input["wineValid"][wine["name"].as_str().unwrap_or_default()].as_bool();
        let game_valid = valid(&input["storedSettings"]["wineVersion"]);
        let default_valid = valid(&input["defaultWine"]);

        // (1) The input rule, and no engine overlay among them.
        if game_valid == Some(false) && default_valid == Some(true) {
            by_rule.push(id.clone());
            assert!(input["engineSettings"].is_null(), "{id}: an engine overlay");
        }
        // (4) The seed rule over every both-invalid case.
        if game_valid == Some(false) && default_valid != Some(true) {
            both_invalid += 1;
            let tree = read_json(&dir.join("tree.json"));
            assert_eq!(
                Value::Array(seed_tree_of(&input)),
                tree,
                "{id}: the seed rule differs from the recorded tree"
            );
        }

        let begin = if is_game_wine_invalid_case(&recorded) {
            derived.push(id.clone());
            let got = game_wine_invalid_begin_of(&recorded);
            // (2) The shape of the recorded both-invalid begin half.
            assert_eq!(got["split"], "none", "{id}");
            assert_eq!(got["prefixUpdated"], false, "{id}");
            let keys = |value: &Value| {
                value
                    .as_object()
                    .unwrap()
                    .keys()
                    .cloned()
                    .collect::<BTreeSet<_>>()
            };
            assert_eq!(keys(&got), keys(&model), "{id}");
            let trace = got["trace"].as_array().expect("a derived trace");
            assert_eq!(trace.len(), model_trace.len(), "{id}");
            assert_eq!(
                trace[..],
                recorded["trace"].as_array().unwrap()[..trace.len()],
                "{id}: the derived trace is not the recorded one's start"
            );
            for (at, (entry, want)) in trace.iter().zip(model_trace).enumerate() {
                assert_eq!(entry["kind"], want["kind"], "{id}: entry {at}");
                assert_eq!(entry["channel"], want["channel"], "{id}: entry {at}");
                assert_eq!(entry["seq"], want["seq"], "{id}: entry {at}");
            }
            assert_eq!(trace[1]["reply"], model_trace[1]["reply"], "{id}");
            assert_eq!(
                (&trace[2]["reply"], &model_trace[2]["reply"]),
                (&json!(true), &json!(false)),
                "{id}"
            );
            got
        } else {
            recorded
        };
        // (5) The finish halves the replay runs with the derivation applied.
        if begin["split"] == "none" {
            early += 1;
        } else {
            finish_halves += 1;
        }
        // (6) The cases holding a Galaxy skip pair, derived or replayed.
        let finish = dir.join("finish.json");
        if finish.exists() {
            let finish = read_json(&finish);
            let trace = finish["trace"].as_array().expect("a finish trace");
            let holds_pair = trace
                .iter()
                .enumerate()
                .any(|(at, entry)| is_galaxy_skip_pair(entry, trace.get(at + 1)));
            if holds_pair && derived.last() == Some(id) {
                galaxy_derived.push(id.clone());
            } else if holds_pair {
                galaxy_replayed += 1;
            }
        }
    }
    assert_eq!(derived, GAME_WINE_INVALID_CASES, "the trace signature");
    assert_eq!(by_rule, GAME_WINE_INVALID_CASES, "the input rule");
    assert_eq!(both_invalid, BOTH_WINES_INVALID_CASES);
    // `FINISH_HALVES_FLOOR` of the replay: 30 recorded early exits and 22 derived ones end in the begin half.
    assert_eq!((finish_halves, early), (339, 52));
    assert_eq!(galaxy_derived, GAME_WINE_INVALID_GALAXY_CASES);
    assert_eq!(
        galaxy_replayed,
        GALAXY_DUMMY_SKIP_CASES - GAME_WINE_INVALID_GALAXY_CASES.len()
    );
    assert_eq!(galaxy_replayed, 19);
}

/// The recorded delta of the game-wine guard (quick 261205-0ya), next to the amended Galaxy one. Reads the
/// recordings and never the op, so it runs on every platform.
#[test]
fn the_prepare_wine_deltas_file_records_the_game_wine_guard() {
    let deltas = read_json(&fixtures().join("golden/prepare_wine/deltas.json"));
    let deltas = deltas.as_object().expect("deltas.json is an object");
    assert_eq!(
        deltas.keys().map(String::as_str).collect::<BTreeSet<_>>(),
        BTreeSet::from([
            GALAXY_DUMMY_SKIP_DELTA,
            GAME_WINE_INVALID_DELTA,
            CROSSOVER_BOTTLE_LINE_DELTA
        ])
    );
    let reason = deltas[GAME_WINE_INVALID_DELTA]
        .as_str()
        .expect("the reason is a string");
    assert!(reason.starts_with("quick 261205-0ya:"), "{reason}");
    assert!(reason.contains("check_wine"), "{reason}");
    assert!(reason.contains("23"), "{reason}");
    assert!(!reason.contains("<HOME>"), "{reason}");
    let galaxy = deltas[GALAXY_DUMMY_SKIP_DELTA]
        .as_str()
        .expect("the reason is a string");
    assert!(galaxy.contains("quick 261205-0ya"), "{galaxy}");
    assert!(galaxy.contains("19"), "{galaxy}");
}

/// The recorded delta of the CrossOver bottle line (quick 261206-dgv): `deltas.json` names it with a reason that
/// opens with the quick id, and exactly the 42 recorded CrossOver cases hold a prefix line that is not the bottle
/// folder's. Reads the recordings and never the op, so it runs on every platform.
#[test]
fn the_prepare_wine_deltas_file_records_the_crossover_bottle_line() {
    let deltas = read_json(&fixtures().join("golden/prepare_wine/deltas.json"));
    let deltas = deltas.as_object().expect("deltas.json is an object");
    assert_eq!(
        deltas.keys().map(String::as_str).collect::<BTreeSet<_>>(),
        BTreeSet::from([
            GALAXY_DUMMY_SKIP_DELTA,
            GAME_WINE_INVALID_DELTA,
            CROSSOVER_BOTTLE_LINE_DELTA
        ])
    );
    let reason = deltas[CROSSOVER_BOTTLE_LINE_DELTA]
        .as_str()
        .expect("the reason is a string");
    assert!(reason.starts_with("quick 261206-dgv:"), "{reason}");
    assert!(reason.contains("42"), "{reason}");
    assert!(reason.contains("Updated CrossOver bottle"), "{reason}");
    assert!(!reason.contains("<HOME>"), "{reason}");

    let mut cases = std::fs::read_dir(fixtures().join("golden/prepare_wine/expected"))
        .expect("the prepare_wine expected directory")
        .map(|entry| entry.unwrap().path().join("begin.json"))
        .collect::<Vec<_>>();
    cases.sort();
    let mut swapped = 0usize;
    for path in cases {
        let begin = read_json(&path);
        let Some(line) = recorded_bottle_line(&begin) else {
            continue;
        };
        swapped += 1;
        let folder = line
            .split_once("\" at ")
            .expect("the bottle line names a folder")
            .1;
        let recorded = begin["trace"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|entry| entry["kind"] == "backend-log")
            .filter_map(|entry| entry["text"].as_str())
            .find(|text| text.starts_with("Created/Updated Wineprefix at "))
            .expect("a recorded prefix line");
        assert_ne!(
            recorded,
            format!("Created/Updated Wineprefix at {folder}"),
            "{path:?}: the recording already names the bottle folder"
        );
    }
    assert_eq!(swapped, CROSSOVER_BOTTLE_LINE_CASES);
}

#[test]
#[cfg(not(unix))]
fn the_prepare_wine_replay_is_unix_only() {
    println!("golden prepare_wine: skipped on this platform (POSIX recordings, WR-10)");
}
