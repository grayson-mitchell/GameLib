//! The running-game check before an uninstall is handed to Steam (quick 261228-ue7). On Windows and Linux
//! mode `delegate` refuses a game it can see running; a check that fails hands over, because GameLib
//! deletes nothing and Steam decides. Mode `gamelib` refuses both. macOS asks nothing before it hands over.
//!
//! Scripted ports stand in for every effect and record each call in order. No process starts and no URL
//! opens: the home is a fresh temp directory per test.

use std::cell::RefCell;
use std::fs;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, MutexGuard, Once};
use std::time::Duration;

use gamelib_core::clock::Clock;
use gamelib_core::shutdown::Shutdown;
use gamelib_depot::JobHost;
use gamelib_i18n::Catalog;
use gamelib_steaminstall::ops::dispatch;
use gamelib_steaminstall::ports::{
    Acquired, Frontend, HelperOutput, HelperRun, InstallCm, InstallCtx, InstallPaths, JobRunner,
    LibOwner, Opener, PollOps, PromptAcks, SafetyOps, Sleeper,
};
use gamelib_steaminstall::uninstall::{uninstall_native, UninstallArgs};
use gamelib_steaminstall::update::UpdateSettings;
use serde_json::{json, Value};

const APP: &str = "730";
const APP_NUMBER: u64 = 730;
const URL: &str = "steam://uninstall/730";
const PS: [&str; 5] = ["/bin/ps", "-A", "-ww", "-o", "args="];

fn locked<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

// ---------------------------------------------------------------------------------------------
// The log of the test's own thread
// ---------------------------------------------------------------------------------------------

thread_local! {
    static WARNINGS: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
}

struct Capture;

impl log::Log for Capture {
    fn enabled(&self, _metadata: &log::Metadata) -> bool {
        true
    }
    fn log(&self, record: &log::Record) {
        if record.level() == log::Level::Warn {
            WARNINGS.with(|w| w.borrow_mut().push(record.args().to_string()));
        }
    }
    fn flush(&self) {}
}

fn capture_warnings() {
    static ONCE: Once = Once::new();
    ONCE.call_once(|| {
        log::set_logger(&Capture).expect("no other logger in this test binary");
        log::set_max_level(log::LevelFilter::Trace);
    });
    WARNINGS.with(|w| w.borrow_mut().clear());
}

fn warnings() -> Vec<String> {
    WARNINGS.with(|w| w.borrow().clone())
}

// ---------------------------------------------------------------------------------------------
// The scripted world
// ---------------------------------------------------------------------------------------------

/// What the strict running read answers.
#[derive(Clone, Copy, Debug)]
enum Read {
    Id(u64),
    Fails,
}

/// What the process list shows.
#[derive(Clone, Copy, Debug)]
enum Ps {
    Game,
    EntryFolder,
    Nothing,
    Fails,
}

struct World {
    home: tempfile::TempDir,
    read: Read,
    ps: Ps,
    /// Whether the renderer shows the game as playing.
    playing: Mutex<bool>,
    /// Every effect, in order, as `(what, argument)`.
    calls: Mutex<Vec<(String, Value)>>,
    /// A title with several installs: the library entry names this folder, not the native one.
    entry_folder: Mutex<Option<PathBuf>>,
    /// What the native manifest read answers; `None`: the scripted ports refuse the removal ops.
    native_acf: Mutex<Option<Result<Value, String>>>,
    /// Takes the native manifest's place while the process list is read: a move made during the check.
    moved_during_check: Mutex<Option<Result<Value, String>>>,
}

impl World {
    /// A Steam library holding the game's folder and nothing else.
    fn new(read: Read, ps: Ps) -> Arc<World> {
        capture_warnings();
        let world = Arc::new(World {
            home: tempfile::tempdir().expect("a temp home"),
            read,
            ps,
            playing: Mutex::new(false),
            calls: Mutex::new(Vec::new()),
            entry_folder: Mutex::new(None),
            native_acf: Mutex::new(None),
            moved_during_check: Mutex::new(None),
        });
        fs::create_dir_all(world.game_folder()).expect("the game folder");
        fs::write(
            world
                .steam_root()
                .join("steamapps")
                .join("libraryfolders.vdf"),
            format!(
                "\"libraryfolders\"\n{{\n\t\"0\"\n\t{{\n\t\t\"path\"\t\t\"{}\"\n\t}}\n}}\n",
                world.steam_root().to_string_lossy().replace('\\', "\\\\")
            ),
        )
        .expect("a libraryfolders.vdf");
        world
    }

    fn root(&self) -> PathBuf {
        fs::canonicalize(self.home.path()).expect("canonical home")
    }

    fn steam_root(&self) -> PathBuf {
        self.root().join("Steam")
    }

    fn game_folder(&self) -> PathBuf {
        self.steam_root()
            .join("steamapps")
            .join("common")
            .join("Oracle Game")
    }

    fn ctx(self: &Arc<World>, platform: &'static str) -> InstallCtx {
        let root = self.root();
        InstallCtx {
            cm: self.clone(),
            owner: self.clone(),
            poll: self.clone(),
            safety: self.clone(),
            jobs: self.clone(),
            frontend: self.clone(),
            opener: self.clone(),
            helper: self.clone(),
            acks: self.clone(),
            sleeper: self.clone(),
            clock: self.clone(),
            paths: InstallPaths {
                home: root.clone(),
                user_data: root.join("GameLib"),
                manifest_cache_dir: root.join("GameLib").join("depot-manifests"),
                locales_dir: root.join("locales"),
            },
            catalog: Arc::new(Catalog::default()),
            platform,
            shutdown: Shutdown::new(),
        }
    }

    fn uninstall(self: &Arc<World>, platform: &'static str, mode: &str) -> Value {
        let args: UninstallArgs = serde_json::from_value(json!({
            "appId": APP,
            "mode": mode,
            "roots": {
                "steamRoot": self.steam_root().to_string_lossy(),
                "bottleSteamappsRoot": null,
                "bridgeSteamappsRoot": null
            },
            "knownInstalls": [],
            "protectedRoots": []
        }))
        .expect("uninstall args");
        uninstall_native(&self.ctx(platform), &args)
    }

    fn note(&self, what: &str, args: Value) {
        locked(&self.calls).push((what.to_string(), args));
    }

    fn calls_to(&self, what: &str) -> Vec<Value> {
        locked(&self.calls)
            .iter()
            .filter(|(w, _)| w == what)
            .map(|(_, a)| a.clone())
            .collect()
    }

    fn position(&self, what: &str) -> usize {
        locked(&self.calls)
            .iter()
            .position(|(w, _)| w == what)
            .unwrap_or_else(|| panic!("{what} was not called"))
    }

    fn notices(&self) -> Vec<Value> {
        self.calls_to("steamRequestNotice")
            .iter()
            .map(|payload| payload[0]["kind"].clone())
            .collect()
    }

    /// Nothing was handed to Steam, and nothing was removed.
    fn assert_stopped(&self, at: &str) {
        for untouched in [
            "open",
            "steampoll_uninstall_start",
            "steampoll_adoption_unwatch",
            "steampoll_acf_remove_copy",
        ] {
            assert!(self.calls_to(untouched).is_empty(), "{at}: {untouched}");
        }
        assert!(self.game_folder().is_dir(), "{at}: the folder stays");
        let done = self.calls_to("gameStatusUpdate");
        assert_eq!(done.len(), 1, "{at}: {done:?}");
        assert_eq!(done[0][0]["status"], "done", "{at}");
    }

    fn assert_refused_running(&self, answer: &Value, at: &str) {
        assert_eq!(answer["refused"], true, "{at}: {answer}");
        assert_eq!(
            answer["stderr"],
            format!("Refused to uninstall: {APP} is running"),
            "{at}"
        );
        assert!(answer.get("clearPendingAdoption").is_none(), "{at}");
        assert_eq!(self.notices(), [json!("uninstall-refused-running")], "{at}");
        self.assert_stopped(at);
    }

    fn assert_handed_over(&self, answer: &Value, at: &str) {
        assert!(answer.get("refused").is_none(), "{at}: {answer}");
        assert_eq!(answer["clearPendingAdoption"], true, "{at}: {answer}");
        assert_eq!(answer["handedOffToSteam"], true, "{at}: {answer}");
        assert_eq!(self.calls_to("open"), [json!(URL)], "{at}");
        assert_eq!(self.calls_to("steampoll_uninstall_start").len(), 1, "{at}");
        assert!(self.notices().is_empty(), "{at}");
        assert!(self.calls_to("gameStatusUpdate").is_empty(), "{at}");
    }
}

impl InstallCm for World {
    fn acquire(&self, _reason: &str, _app_name: Option<&str>) -> Acquired {
        Acquired::Refused {
            refusal: "not-signed-in".to_string(),
        }
    }
    fn acquire_open(&self, _reason: &str) -> Option<u32> {
        None
    }
    fn release(&self, _lease_id: u32) {}
    fn licenses(&self, _lease_id: u32) -> Result<Value, String> {
        Err("unused".to_string())
    }
    fn product_info(
        &self,
        _lease_id: u32,
        _apps: Vec<u32>,
        _packages: Vec<u32>,
        _incl_tokens: bool,
        _timeout: Option<Duration>,
    ) -> Result<Value, String> {
        Err("unused".to_string())
    }
    fn depot_key(&self, _lease_id: u32, _app_id: u32, _depot_id: u32) -> Result<Value, String> {
        Err("unused".to_string())
    }
    fn manifest_request_code(
        &self,
        _lease_id: u32,
        _app_id: u32,
        _depot_id: u32,
        _manifest_id: String,
        _branch: String,
    ) -> Result<Value, String> {
        Err("unused".to_string())
    }
    fn content_servers(&self, _lease_id: u32, _app_id: Option<u32>) -> Result<Value, String> {
        Err("unused".to_string())
    }
    fn anon_product_info(
        &self,
        _apps: Vec<u32>,
        _packages: Vec<u32>,
        _incl_tokens: bool,
        _timeout: Option<Duration>,
    ) -> Result<Value, String> {
        Err("unused".to_string())
    }
    fn ensure_client_ready(&self, _app_id: &str) -> Value {
        json!({ "status": "ready", "ready": true })
    }
    fn persisted_steam_id64(&self) -> Option<String> {
        None
    }
}

impl LibOwner for World {
    fn op(&self, op: &str, args: Value) -> Result<Value, String> {
        self.note(op, args);
        if op == "steamlib_uninstall_observe" && locked(&self.native_acf).is_some() {
            return Ok(Value::Null);
        }
        Err("unused".to_string())
    }
    fn entry(&self, _app_id: &str) -> Option<Value> {
        let folder = locked(&self.entry_folder)
            .clone()
            .unwrap_or_else(|| self.game_folder());
        Some(json!({
            "title": "Oracle Game",
            "install": { "install_path": folder.to_string_lossy() }
        }))
    }
}

impl PollOps for World {
    fn op(&self, op: &str, args: Value) -> Result<Value, String> {
        self.note(op, args.clone());
        match op {
            "steampoll_read_running_app_id" => {
                assert_eq!(args, json!({ "strict": true }));
                match self.read {
                    Read::Id(id) => Ok(json!(id)),
                    Read::Fails => Err("scripted: the registry could not be read".to_string()),
                }
            }
            "steampoll_next_notice_seq" => Ok(json!(7)),
            "steampoll_acf_read_state" => {
                assert_eq!(args["source"], "native", "only the native manifest is read");
                locked(&self.native_acf).clone().unwrap_or(Ok(Value::Null))
            }
            "steampoll_acf_remove_copy" => {
                assert_eq!(
                    args["source"], "native",
                    "only the native install is removed"
                );
                Ok(json!({ "status": "removed", "manifestOnly": false, "bridgeBottle": null }))
            }
            _ => Ok(Value::Null),
        }
    }
}

impl SafetyOps for World {
    fn op(&self, op: &str, args: Value) -> Result<Value, String> {
        self.note(op, args.clone());
        if locked(&self.native_acf).is_none() {
            return Err("unused".to_string());
        }
        let items: Vec<Value> = args["targets"]
            .as_array()
            .map(|targets| {
                targets
                    .iter()
                    .map(|t| {
                        json!({
                            "id": t["id"],
                            "verdict": "yes",
                            "reason": "ok",
                            "isLink": false,
                            "absent": false,
                        })
                    })
                    .collect()
            })
            .unwrap_or_default();
        Ok(json!({ "overall": "yes", "items": items }))
    }
}

impl JobRunner for World {
    fn run(&self, _op: &str, _request: &Value, _host: Arc<dyn JobHost>) -> Result<Value, String> {
        Err("unused".to_string())
    }
    fn cancel(&self, _job_id: &str) -> bool {
        false
    }
}

impl Frontend for World {
    fn emit(&self, channel: &str, payload: Value) {
        self.note(channel, payload);
    }
    fn bus(&self, _event: &str, _payload: Value) {}
    fn is_playing(&self, _app_id: &str) -> bool {
        *locked(&self.playing)
    }
}

impl Opener for World {
    fn open(&self, url: &str) -> Result<(), String> {
        self.note("open", json!(url));
        Ok(())
    }
}

impl HelperRun for World {
    fn run(&self, argv: Vec<String>, _timeout: Duration) -> HelperOutput {
        assert_eq!(
            argv, PS,
            "the one helper of an uninstall here is the process list"
        );
        self.note("ps", json!(argv));
        if let Some(moved) = locked(&self.moved_during_check).take() {
            *locked(&self.native_acf) = Some(moved);
        }
        let line = |folder: PathBuf| format!("{}\n", folder.join("game").to_string_lossy());
        let (code, stdout) = match self.ps {
            Ps::Game => (0, line(self.game_folder())),
            // A program running from the folder the library entry names.
            Ps::EntryFolder => (
                0,
                line(locked(&self.entry_folder).clone().unwrap_or_default()),
            ),
            // A folder whose name only starts with the game's.
            Ps::Nothing => (0, line(self.game_folder().with_file_name("Oracle Game 2"))),
            Ps::Fails => (1, String::new()),
        };
        HelperOutput {
            code: Some(code),
            stdout,
            ..HelperOutput::default()
        }
    }
}

impl PromptAcks for World {
    fn get(&self, _app_id: &str) -> Option<String> {
        None
    }
    fn set(&self, _app_id: &str, _target_build: &str) -> Result<(), String> {
        Ok(())
    }
}

impl Sleeper for World {
    fn sleep(&self, _duration: Duration) {}
}

impl Clock for World {
    fn now_ms(&self) -> u64 {
        0
    }
}

// ---------------------------------------------------------------------------------------------
// Mode `delegate`
// ---------------------------------------------------------------------------------------------

/// R1: the running read names the game.
#[test]
fn a_game_read_as_running_is_refused_before_steam_is_asked() {
    for platform in ["win32", "linux"] {
        let world = World::new(Read::Id(APP_NUMBER), Ps::Nothing);
        let answer = world.uninstall(platform, "delegate");
        world.assert_refused_running(&answer, platform);
    }
}

/// R1: the read names nothing, the process list shows a program in the game's folder.
#[test]
fn a_linux_process_in_the_games_folder_is_refused_before_steam_is_asked() {
    let world = World::new(Read::Id(0), Ps::Game);
    let answer = world.uninstall("linux", "delegate");
    world.assert_refused_running(&answer, "linux");
}

/// R2: nothing of the game runs.
#[test]
fn a_game_not_running_is_handed_to_steam_after_the_read() {
    for platform in ["win32", "linux"] {
        for read in [Read::Id(0), Read::Id(440)] {
            let at = format!("{platform} {read:?}");
            let world = World::new(read, Ps::Nothing);
            let answer = world.uninstall(platform, "delegate");
            world.assert_handed_over(&answer, &at);
            assert!(
                world.position("steampoll_read_running_app_id") < world.position("open"),
                "{at}: the read comes before the URL"
            );
            let lists = usize::from(platform == "linux");
            assert_eq!(world.calls_to("ps").len(), lists, "{at}");
            assert!(warnings().is_empty(), "{at}: {:?}", warnings());
        }
    }
}

/// R3: the read fails and the process list sees the game.
#[test]
fn a_failed_read_still_refuses_a_game_the_process_list_sees() {
    let world = World::new(Read::Fails, Ps::Game);
    let answer = world.uninstall("linux", "delegate");
    world.assert_refused_running(&answer, "linux");
}

/// R4: a check that fails does not block, and each failure is one warning with a fixed word.
#[test]
fn a_failed_check_hands_the_uninstall_to_steam() {
    for (platform, read, ps, failed) in [
        ("win32", Read::Fails, Ps::Nothing, &["app-id read"][..]),
        ("linux", Read::Fails, Ps::Nothing, &["app-id read"][..]),
        ("linux", Read::Id(0), Ps::Fails, &["process list"][..]),
        (
            "linux",
            Read::Fails,
            Ps::Fails,
            &["app-id read", "process list"][..],
        ),
    ] {
        let at = format!("{platform} {read:?} {ps:?}");
        let world = World::new(read, ps);
        let answer = world.uninstall(platform, "delegate");
        world.assert_handed_over(&answer, &at);
        let warned = warnings();
        assert_eq!(warned.len(), failed.len(), "{at}: {warned:?}");
        for (warning, word) in warned.iter().zip(failed) {
            assert!(warning.contains(APP), "{at}: {warning}");
            assert!(warning.contains(word), "{at}: {warning}");
            assert!(!warning.contains("Oracle Game"), "{at}: {warning}");
            assert!(!warning.contains("scripted"), "{at}: {warning}");
        }
    }
}

/// R7: macOS asks nothing before it hands over.
#[test]
fn macos_hands_over_without_a_running_check() {
    let world = World::new(Read::Id(APP_NUMBER), Ps::Game);
    let answer = world.uninstall("darwin", "delegate");
    world.assert_handed_over(&answer, "darwin");
    assert!(world.calls_to("steampoll_read_running_app_id").is_empty());
    assert!(world.calls_to("ps").is_empty());
}

// ---------------------------------------------------------------------------------------------
// Mode `gamelib`: GameLib would delete, so it refuses on either answer
// ---------------------------------------------------------------------------------------------

/// R5.
#[test]
fn gamelib_refuses_to_delete_a_running_game() {
    for (platform, read, ps) in [
        ("win32", Read::Id(APP_NUMBER), Ps::Nothing),
        ("linux", Read::Id(APP_NUMBER), Ps::Nothing),
        ("linux", Read::Id(0), Ps::Game),
    ] {
        let at = format!("{platform} {read:?} {ps:?}");
        let world = World::new(read, ps);
        let answer = world.uninstall(platform, "gamelib");
        world.assert_refused_running(&answer, &at);
    }
}

/// A refused game that is shown as playing keeps that status: no `done` is sent for it.
#[test]
fn a_refused_game_shown_playing_gets_no_done() {
    for (mode, read) in [
        ("gamelib", Read::Id(APP_NUMBER)),
        ("delegate", Read::Id(APP_NUMBER)),
        ("gamelib", Read::Fails),
    ] {
        let world = World::new(read, Ps::Nothing);
        *locked(&world.playing) = true;
        let answer = world.uninstall("win32", mode);
        assert_eq!(answer["refused"], true, "{mode} {read:?}: {answer}");
        assert_eq!(world.notices().len(), 1, "{mode} {read:?}");
        assert!(
            world.calls_to("gameStatusUpdate").is_empty(),
            "{mode} {read:?}"
        );
    }
}

/// R6.
#[test]
fn gamelib_refuses_to_delete_when_the_check_fails() {
    for platform in ["win32", "linux"] {
        let world = World::new(Read::Fails, Ps::Nothing);
        let answer = world.uninstall(platform, "gamelib");
        assert_eq!(answer["refused"], true, "{platform}: {answer}");
        assert_eq!(
            world.notices(),
            [json!("uninstall-check-failed")],
            "{platform}"
        );
        world.assert_stopped(platform);
    }
}

// ---------------------------------------------------------------------------------------------
// `nativeCopy`: the native install's own path (quick 261230-l5r)
// ---------------------------------------------------------------------------------------------

/// What the native manifest reads for the game in the Steam library.
fn installed_at(folder: PathBuf) -> Result<Value, String> {
    Ok(json!({
        "state": "installed",
        "stateFlags": 4,
        "installPath": folder.to_string_lossy(),
        "sizeOnDisk": "0",
        "buildid": "1",
    }))
}

/// A title with several installs: the library entry names the bridge bottle's folder, the native
/// manifest the Steam library's.
fn several_installs(ps: Ps) -> Arc<World> {
    let world = World::new(Read::Id(0), ps);
    *locked(&world.entry_folder) = Some(world.root().join(
        "Library/Application Support/CrossOver/Bottles/GameLibSteamBridge-730/drive_c/steamapps/common/Oracle Game",
    ));
    *locked(&world.native_acf) = Some(installed_at(world.game_folder()));
    world
}

fn args_of(world: &World, mode: &str, native_copy: Value) -> Value {
    json!({
        "appId": APP,
        "mode": mode,
        "roots": {
            "steamRoot": world.steam_root().to_string_lossy(),
            "bottleSteamappsRoot": null,
            "bridgeSteamappsRoot": null
        },
        "knownInstalls": [],
        "protectedRoots": [],
        "nativeCopy": native_copy,
        "expectedPath": world.game_folder().to_string_lossy()
    })
}

fn uninstall_native_copy(world: &Arc<World>, mode: &str) -> Value {
    let args: UninstallArgs =
        serde_json::from_value(args_of(world, mode, json!(true))).expect("uninstall args");
    uninstall_native(&world.ctx("darwin"), &args)
}

fn assert_removed_native(world: &World, answer: &Value, at: &str) {
    assert!(answer.get("refused").is_none(), "{at}: {answer}");
    assert!(answer.get("failed").is_none(), "{at}: {answer}");
    let removed = world.calls_to("steampoll_acf_remove_copy");
    assert_eq!(removed.len(), 1, "{at}");
    assert_eq!(removed[0]["source"], "native", "{at}");
}

/// Mode `gamelib`: the process check asks for the native folder, so a program in the folder the
/// entry names does not stop it (the sweep's own check covers every install), and one in the
/// native folder does.
#[test]
fn native_copy_in_gamelib_checks_and_removes_the_native_install() {
    let world = several_installs(Ps::EntryFolder);
    let answer = uninstall_native_copy(&world, "gamelib");
    assert_removed_native(&world, &answer, "gamelib");
    assert_eq!(world.calls_to("ps").len(), 1);

    let world = several_installs(Ps::Game);
    let answer = uninstall_native_copy(&world, "gamelib");
    assert_eq!(answer["refused"], true, "{answer}");
    assert!(world.calls_to("steampoll_acf_remove_copy").is_empty());
    assert_eq!(world.notices(), [json!("uninstall-refused-running")]);
}

#[test]
fn native_copy_in_delegate_opens_steam_where_the_plain_uninstall_refuses() {
    let world = several_installs(Ps::Nothing);
    let answer = uninstall_native_copy(&world, "delegate");
    world.assert_handed_over(&answer, "nativeCopy");

    let world = several_installs(Ps::Nothing);
    let answer = world.uninstall("darwin", "delegate");
    assert_eq!(answer["refused"], true, "{answer}");
    assert!(world.calls_to("open").is_empty());
}

#[test]
fn native_copy_in_direct_removes_the_native_install() {
    let world = several_installs(Ps::Nothing);
    let answer = uninstall_native_copy(&world, "direct");
    assert_removed_native(&world, &answer, "direct");
}

#[test]
fn native_copy_is_refused_when_the_manifest_cannot_name_the_folder() {
    for acf in [
        Ok(json!({ "state": "absent" })),
        Ok(json!({ "state": "downloading", "installPath": "/x/steamapps/common/G" })),
        Ok(json!({ "state": "unknown" })),
        Ok(json!({ "state": "installed", "installPath": "" })),
        Ok(json!({ "state": "installed" })),
        Err("scripted: unreadable".to_string()),
    ] {
        for mode in ["gamelib", "direct", "delegate"] {
            let at = format!("{mode} {acf:?}");
            let world = several_installs(Ps::Nothing);
            *locked(&world.native_acf) = Some(acf.clone());
            let answer = uninstall_native_copy(&world, mode);
            assert_eq!(answer["refused"], true, "{at}: {answer}");
            assert!(world.calls_to("open").is_empty(), "{at}");
            assert!(
                world.calls_to("steampoll_acf_remove_copy").is_empty(),
                "{at}"
            );
            assert!(world.game_folder().is_dir(), "{at}");
        }
    }
}

#[test]
fn native_copy_outside_every_steam_library_is_refused() {
    let world = several_installs(Ps::Nothing);
    *locked(&world.native_acf) = Some(installed_at(
        world.root().join("Elsewhere/steamapps/common/Oracle Game"),
    ));
    let answer = uninstall_native_copy(&world, "delegate");
    assert_eq!(answer["refused"], true, "{answer}");
    assert!(world.calls_to("open").is_empty());
}

#[test]
fn native_copy_is_a_bad_argument_with_bottle_mode_or_when_not_a_boolean() {
    let world = several_installs(Ps::Nothing);
    let ctx = world.ctx("darwin");
    let settings = UpdateSettings {
        default_steam_path: world.steam_root().to_string_lossy().into_owned(),
        steam_bottle: None,
    };
    let op = "steaminstall_uninstall_native";
    let refused = |mode: &str, native_copy: Value| {
        let args = [args_of(&world, mode, native_copy)];
        dispatch(op, Some(&ctx), &settings, &args) == Err(format!("{op}:bad-args"))
    };
    assert!(refused("bottle", json!(true)));
    assert!(refused("bottle", json!(false)));
    for bad in [json!("true"), json!(1), Value::Null] {
        assert!(refused("delegate", bad.clone()), "{bad}");
    }
    assert!(locked(&world.calls).is_empty(), "nothing was asked");

    // The op takes the member through its key list.
    let answer = dispatch(
        op,
        Some(&ctx),
        &settings,
        &[args_of(&world, "delegate", json!(true))],
    )
    .expect("an answer");
    world.assert_handed_over(&answer, "dispatched");
}

/// The path the user confirmed is an expectation only: a manifest that names another folder is refused in every
/// mode, and neither folder is deleted or handed to Steam.
#[test]
fn native_copy_is_refused_when_the_install_is_not_where_the_user_saw_it() {
    for mode in ["gamelib", "direct", "delegate"] {
        let world = several_installs(Ps::Nothing);
        let elsewhere = world.root().join("Library2/steamapps/common/Oracle Game");
        let mut args = args_of(&world, mode, json!(true));
        args["expectedPath"] = json!(elsewhere.to_string_lossy());
        let args: UninstallArgs = serde_json::from_value(args).expect("uninstall args");
        let answer = uninstall_native(&world.ctx("darwin"), &args);
        assert_eq!(answer["refused"], true, "{mode}: {answer}");
        assert!(world.calls_to("open").is_empty(), "{mode}");
        assert!(
            world.calls_to("steampoll_acf_remove_copy").is_empty(),
            "{mode}"
        );
        assert!(world.game_folder().is_dir(), "{mode}");
    }
}

/// Mode `gamelib` asks Steam first. A move that lands before GameLib's own delete is still refused.
#[test]
fn native_copy_that_moves_during_the_running_check_is_not_deleted() {
    let world = several_installs(Ps::Nothing);
    *locked(&world.moved_during_check) = Some(installed_at(
        world.root().join("Library2/steamapps/common/Oracle Game"),
    ));
    let answer = uninstall_native_copy(&world, "gamelib");
    assert_eq!(answer["refused"], true, "{answer}");
    assert!(world.calls_to("steampoll_acf_remove_copy").is_empty());
}

#[test]
fn expected_path_and_native_copy_only_come_together() {
    let world = several_installs(Ps::Nothing);
    let ctx = world.ctx("darwin");
    let settings = UpdateSettings {
        default_steam_path: world.steam_root().to_string_lossy().into_owned(),
        steam_bottle: None,
    };
    let op = "steaminstall_uninstall_native";
    let bad =
        |args: Value| dispatch(op, Some(&ctx), &settings, &[args]) == Err(format!("{op}:bad-args"));
    let mut without = args_of(&world, "delegate", json!(true));
    without.as_object_mut().map(|a| a.remove("expectedPath"));
    assert!(bad(without), "nativeCopy without expectedPath");
    for wrong in [json!(""), json!(1), Value::Null] {
        let mut args = args_of(&world, "delegate", json!(true));
        args["expectedPath"] = wrong.clone();
        assert!(bad(args), "{wrong}");
    }
    let alone = args_of(&world, "delegate", json!(false));
    assert!(bad(alone), "expectedPath without nativeCopy");
    assert!(world.calls_to("open").is_empty());
}
