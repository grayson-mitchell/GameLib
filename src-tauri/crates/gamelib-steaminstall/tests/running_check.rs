//! The uninstall's running check (`delete::is_process_running_from_folder`) over process tables of every
//! size and every way a `ps` run can end (90.2-32, G-90.2-1-HELPER's uninstall half).
//!
//! A scripted [`HelperRun`] answers the `/bin/ps -A -ww -o args=` argv; no process is spawned and the
//! install folder lives under a fresh temp home (D-20: no real Steam, no real profile).
//!
//! POSIX only. The folder is a fake HOME under a temp dir, matched against `ps` lines with POSIX separators;
//! a Windows host spells it with `\`, and the running check answers `false` on win32 anyway (90.2-38, CI).
#![cfg(unix)]

use std::collections::VecDeque;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use gamelib_core::clock::Clock;
use gamelib_core::shutdown::Shutdown;
use gamelib_depot::JobHost;
use gamelib_i18n::Catalog;
use gamelib_steaminstall::delete::{
    decide_native_delete, game_running, is_process_running_from_folder, NativeDeleteDecision,
};
use gamelib_steaminstall::plan::CancelToken;
use gamelib_steaminstall::ports::{
    Acquired, ExplainedOutput, Frontend, HelperFailure, HelperOutput, HelperRun, InstallCm,
    InstallCtx, InstallPaths, JobRunner, LibOwner, Opener, PollOps, PromptAcks, SafetyOps, Sleeper,
};
use gamelib_steaminstall::update::UpdateSettings;
use gamelib_steaminstall::update_native::{update_registered_game, UpdateNativeArgs};
use gamelib_steaminstall::validate::{validate, ValidateArgs};
use gamelib_steampoll::running_scan::scan_running_app_id;
use serde_json::{json, Value};

/// A bare port set: every port but the helper refuses, the helper answers what the test scripted.
struct World {
    home: tempfile::TempDir,
    reply: Mutex<HelperOutput>,
    /// Why the scripted run has no code, when the test says (an explaining port).
    failure: Mutex<Option<HelperFailure>>,
    /// The executable paths of the running processes. The running read scans them for real over
    /// the library under the temp home.
    processes: Mutex<Vec<PathBuf>>,
    /// Scripted running-read replies, used up before any scan.
    replies: Mutex<VecDeque<Result<Value, String>>>,
    /// The arguments of every running read.
    reads: Mutex<Vec<Value>>,
}

impl World {
    fn answering(reply: HelperOutput) -> Arc<World> {
        Arc::new(World {
            home: tempfile::tempdir().expect("a temp home"),
            reply: Mutex::new(reply),
            failure: Mutex::new(None),
            processes: Mutex::new(Vec::new()),
            replies: Mutex::new(VecDeque::new()),
            reads: Mutex::new(Vec::new()),
        })
    }

    fn root(&self) -> PathBuf {
        std::fs::canonicalize(self.home.path()).expect("canonical home")
    }

    fn folder(&self) -> String {
        self.root()
            .join("Steam/steamapps/common/Test Game")
            .to_string_lossy()
            .into_owned()
    }

    fn ctx(self: &Arc<World>) -> InstallCtx {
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
            platform: "darwin",
            shutdown: Shutdown::new(),
        }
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
    fn op(&self, _op: &str, _args: Value) -> Result<Value, String> {
        Ok(Value::Null)
    }
    fn entry(&self, _app_id: &str) -> Option<Value> {
        None
    }
    fn app_ids(&self) -> Vec<String> {
        Vec::new()
    }
}

impl PollOps for World {
    fn op(&self, op: &str, args: Value) -> Result<Value, String> {
        if op != "steampoll_read_running_app_id" {
            return Ok(Value::Null);
        }
        self.reads.lock().unwrap().push(args.clone());
        if let Some(reply) = self.replies.lock().unwrap().pop_front() {
            return reply;
        }
        let processes = self.processes.lock().unwrap().clone();
        let steam = self.root().join("Steam");
        scan_running_app_id(
            &self.root(),
            Some(&steam.to_string_lossy()),
            args["strict"] == json!(true),
            &move || Ok(processes.clone()),
            args["appId"].as_str().and_then(|id| id.parse().ok()),
        )
        .map(|id| json!(id))
    }
}

impl SafetyOps for World {
    fn op(&self, _op: &str, _args: Value) -> Result<Value, String> {
        Err("unused".to_string())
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
    fn emit(&self, _channel: &str, _payload: Value) {}
    fn bus(&self, _event: &str, _payload: Value) {}
}

impl Opener for World {
    fn open(&self, _url: &str) -> Result<(), String> {
        Ok(())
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
        1_795_953_600_000
    }
}

impl HelperRun for World {
    fn run(&self, argv: Vec<String>, _timeout: Duration) -> HelperOutput {
        assert_eq!(argv, ["/bin/ps", "-A", "-ww", "-o", "args="]);
        self.reply.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }

    fn run_explained(&self, argv: Vec<String>, timeout: Duration) -> ExplainedOutput {
        let output = HelperRun::run(self, argv, timeout);
        let failure = self
            .failure
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone();
        ExplainedOutput { output, failure }
    }
}

/// A port that only implements `run`, so `run_explained` is the trait's default.
struct PlainPort(HelperOutput);

impl HelperRun for PlainPort {
    fn run(&self, _argv: Vec<String>, _timeout: Duration) -> HelperOutput {
        self.0.clone()
    }
}

/// `lines` of unrelated `args` text, about `bytes` long in all.
fn unrelated_table(bytes: usize) -> String {
    let line = "/Applications/Some Program.app/Contents/MacOS/some-program --flag=value\n";
    line.repeat(bytes / line.len() + 1)
}

fn ok_reply(stdout: String) -> HelperOutput {
    HelperOutput {
        stdout,
        stderr: String::new(),
        code: Some(0),
    }
}

#[test]
fn running_check_reads_a_table_larger_than_the_old_cap() {
    let table = unrelated_table(300 * 1024);
    assert!(table.len() > 64 * 1024);
    let world = World::answering(ok_reply(table));
    assert_eq!(
        is_process_running_from_folder(&world.ctx(), &world.folder()),
        Ok(false)
    );
}

#[test]
fn running_check_finds_a_game_line_past_the_old_cap() {
    let world = World::answering(HelperOutput::default());
    let game = format!("{}/Game.app/run --go\n", world.folder());
    let mut table = unrelated_table(250 * 1024);
    table.push_str(&game);
    table.push_str(&unrelated_table(40 * 1024));
    *world.reply.lock().unwrap() = ok_reply(table);
    assert_eq!(
        is_process_running_from_folder(&world.ctx(), &world.folder()),
        Ok(true)
    );
}

/// A run with no code, `stdout` kept, and `failure` as the explaining port's reason.
fn failed_run(stdout: String, failure: HelperFailure) -> Arc<World> {
    let world = World::answering(HelperOutput {
        stdout,
        stderr: String::new(),
        code: None,
    });
    *world.failure.lock().unwrap() = Some(failure);
    world
}

fn check(world: &Arc<World>) -> Result<bool, String> {
    is_process_running_from_folder(&world.ctx(), &world.folder())
}

#[test]
fn running_check_over_a_truncated_table_with_the_game_answers_running() {
    let world = failed_run(
        String::new(),
        HelperFailure::Truncated { kept_bytes: 65_536 },
    );
    let kept = format!(
        "{}\n{}/Game.app/run\n",
        unrelated_table(1000),
        world.folder()
    );
    world.reply.lock().unwrap().stdout = kept;
    assert_eq!(check(&world), Ok(true));
}

#[test]
fn running_check_over_a_truncated_table_without_the_game_refuses_with_the_cap() {
    let world = failed_run(
        unrelated_table(4000),
        HelperFailure::Truncated { kept_bytes: 65_536 },
    );
    let err = check(&world).expect_err("a truncated table that does not show the game refuses");
    assert!(err.contains("cap"), "{err}");
    assert!(!err.contains("timed out"), "{err}");
}

#[test]
fn running_check_timeout_says_timed_out() {
    let world = failed_run(String::new(), HelperFailure::TimedOut);
    assert_eq!(check(&world), Err("ps timed out after 2000 ms".to_string()));
}

#[test]
fn running_check_spawn_failure_says_it_could_not_start() {
    let world = failed_run(String::new(), HelperFailure::SpawnFailed);
    let err = check(&world).expect_err("a spawn failure refuses");
    assert!(err.contains("could not start"), "{err}");
}

#[test]
fn running_check_blocking_call_failure_says_so() {
    let world = failed_run(String::new(), HelperFailure::BlockingCallFailed);
    let err = check(&world).expect_err("a blocking call failure refuses");
    assert!(err.contains("blocking call"), "{err}");
}

#[test]
fn running_check_on_a_port_that_does_not_explain_keeps_the_90_1_message() {
    let world = World::answering(HelperOutput::default());
    let mut ctx = world.ctx();
    ctx.helper = Arc::new(PlainPort(HelperOutput::default()));
    assert_eq!(
        is_process_running_from_folder(&ctx, &world.folder()),
        Err("ps timed out after 2000 ms".to_string())
    );
}

// ---------------------------------------------------------------------------------------------
// The decision with a game that shows only a relative command line
// (todo 2026-12-03-steam-uninstall-running-check-misses-a-game-only-steam-error-16-catches)
// ---------------------------------------------------------------------------------------------

const WAZHACK: (&str, &str) = ("264160", "WazHack");
const BASTION: (&str, &str) = ("107100", "Bastion");

/// A world where each of `games` is installed under the temp home and has a process running from
/// its folder, while `ps` shows only the relative command line the game was started with.
fn playing(games: &[(&str, &str)]) -> Arc<World> {
    let world = World::answering(ok_reply("./WazHack\n".to_string()));
    let steamapps = world.root().join("Steam/steamapps");
    std::fs::create_dir_all(&steamapps).unwrap();
    for (app_id, folder) in games {
        std::fs::write(
            steamapps.join(format!("appmanifest_{app_id}.acf")),
            format!(
                "\"AppState\"\n{{\n\t\"appid\"\t\t\"{app_id}\"\n\t\"installdir\"\t\t\"{folder}\"\n\t\"StateFlags\"\t\t\"4\"\n}}\n"
            ),
        )
        .unwrap();
        world
            .processes
            .lock()
            .unwrap()
            .push(steamapps.join("common").join(folder).join(folder));
    }
    world
}

fn decide(world: &Arc<World>, ctx: &InstallCtx, game: (&str, &str)) -> NativeDeleteDecision {
    let folder = world
        .root()
        .join("Steam/steamapps/common")
        .join(game.1)
        .to_string_lossy()
        .into_owned();
    decide_native_delete(ctx, game.0, Some(&folder))
}

/// The case of the todo. It passes without a change here: `41f68fc03c` added the scan by
/// executable path, which finds a process whatever its command line says.
#[test]
fn a_running_game_with_a_relative_command_line_is_refused() {
    let world = playing(&[WAZHACK]);
    assert_eq!(
        decide(&world, &world.ctx(), WAZHACK),
        NativeDeleteDecision::RefusedRunning
    );
}

/// The gap that was left: the scan answers one app id, the lowest, so the game being uninstalled
/// was missed while another one ran.
#[test]
fn a_running_game_is_refused_while_a_game_with_a_lower_app_id_also_runs() {
    let world = playing(&[BASTION, WAZHACK]);
    assert_eq!(
        decide(&world, &world.ctx(), WAZHACK),
        NativeDeleteDecision::RefusedRunning
    );
}

fn reads(world: &Arc<World>) -> Vec<Value> {
    world.reads.lock().unwrap().clone()
}

const THIRD: (&str, &str) = ("4000", "Third Game");

#[test]
fn two_other_games_running_do_not_refuse_a_third_and_the_read_is_made_twice() {
    let world = playing(&[BASTION, WAZHACK]);
    assert_eq!(
        decide(&world, &world.ctx(), THIRD),
        NativeDeleteDecision::Fallback {
            why: "helper-missing".to_string()
        }
    );
    assert_eq!(
        reads(&world),
        [
            json!({ "strict": true }),
            json!({ "strict": true, "appId": THIRD.0 })
        ]
    );
}

#[test]
fn a_first_answer_of_zero_or_the_target_is_not_asked_again() {
    let idle = playing(&[]);
    assert_eq!(
        decide(&idle, &idle.ctx(), WAZHACK),
        NativeDeleteDecision::Fallback {
            why: "helper-missing".to_string()
        }
    );
    assert_eq!(reads(&idle), [json!({ "strict": true })]);

    let running = playing(&[WAZHACK]);
    assert_eq!(
        decide(&running, &running.ctx(), WAZHACK),
        NativeDeleteDecision::RefusedRunning
    );
    assert_eq!(reads(&running), [json!({ "strict": true })]);
}

#[test]
fn a_second_read_that_fails_refuses_the_delete() {
    let world = playing(&[]);
    world
        .replies
        .lock()
        .unwrap()
        .extend([Ok(json!(107100)), Err("boom".to_string())]);
    assert_eq!(
        decide(&world, &world.ctx(), WAZHACK),
        NativeDeleteDecision::Refused {
            reason: "running-check-failed".to_string()
        }
    );
    assert_eq!(reads(&world).len(), 2);
}

#[test]
fn only_macos_asks_a_second_time() {
    for platform in ["win32", "linux"] {
        let world = playing(&[]);
        world.replies.lock().unwrap().push_back(Ok(json!(107100)));
        let mut ctx = world.ctx();
        ctx.platform = platform;
        assert_eq!(
            decide(&world, &ctx, WAZHACK),
            NativeDeleteDecision::Fallback {
                why: "unsupported-platform".to_string()
            },
            "{platform}"
        );
        assert_eq!(reads(&world), [json!({ "strict": true })], "{platform}");
    }
}

#[test]
fn update_and_verify_refuse_a_running_game_while_a_game_with_a_lower_app_id_also_runs() {
    let world = playing(&[BASTION, WAZHACK]);
    let ctx = world.ctx();
    let settings = UpdateSettings {
        default_steam_path: world.root().join("Steam").to_string_lossy().into_owned(),
        steam_bottle: None,
    };
    let update = |app_id: &str| {
        let args = UpdateNativeArgs {
            app_id: app_id.to_string(),
            experimental_install_app: false,
        };
        update_registered_game(&ctx, &settings, &args)["error"].to_string()
    };
    let verify = |app_id: &str| {
        let app_id = app_id.to_string();
        format!(
            "{:?}",
            validate(&ctx, &ValidateArgs { app_id }, &CancelToken::new())
        )
    };
    assert!(update(WAZHACK.0).contains("before updating it"));
    assert!(verify(WAZHACK.0).contains("before verifying it"));
    assert_eq!(
        reads(&world),
        vec![json!({ "strict": false, "appId": WAZHACK.0 }); 2]
    );
    // Neither running game is this one.
    assert!(!update(THIRD.0).contains("before updating it"));
    assert!(!verify(THIRD.0).contains("before verifying it"));
}

// ---------------------------------------------------------------------------------------------
// `game_running`: the one running check over every install of a game (quick 261230-l5r)
// ---------------------------------------------------------------------------------------------

/// Two install folders under the temp home.
fn two_folders(world: &Arc<World>) -> [String; 2] {
    [
        world.folder(),
        world
            .root()
            .join("Bottles/GameLibSteam/drive_c/Steam/steamapps/common/Test Game")
            .to_string_lossy()
            .into_owned(),
    ]
}

#[test]
fn game_running_answers_by_app_id_and_by_the_second_macos_read() {
    for replies in [
        vec![Ok(json!(264160))],
        vec![Ok(json!(107100)), Ok(json!(264160))],
    ] {
        let world = World::answering(ok_reply(String::new()));
        let asked = replies.len();
        world.replies.lock().unwrap().extend(replies);
        let folders = two_folders(&world);
        assert_eq!(game_running(&world.ctx(), WAZHACK.0, &folders), Ok(true));
        assert_eq!(reads(&world).len(), asked);
    }
}

#[test]
fn game_running_looks_under_every_folder_it_is_given() {
    for found in [0, 1] {
        let world = World::answering(ok_reply(String::new()));
        let folders = two_folders(&world);
        *world.reply.lock().unwrap() = ok_reply(format!("{}/game\n", folders[found]));
        world.replies.lock().unwrap().push_back(Ok(json!(0)));
        assert_eq!(
            game_running(&world.ctx(), WAZHACK.0, &folders),
            Ok(true),
            "folder {found}"
        );
    }
    let world = World::answering(ok_reply("/bin/sleep 1\n".to_string()));
    world.replies.lock().unwrap().push_back(Ok(json!(0)));
    let folders = two_folders(&world);
    assert_eq!(game_running(&world.ctx(), WAZHACK.0, &folders), Ok(false));
}

#[test]
fn game_running_cannot_tell_is_an_error() {
    let folders = |world: &Arc<World>| two_folders(world).to_vec();

    let world = World::answering(ok_reply(String::new()));
    world
        .replies
        .lock()
        .unwrap()
        .push_back(Err("scripted: unreadable".to_string()));
    assert!(game_running(&world.ctx(), WAZHACK.0, &folders(&world)).is_err());

    let world = World::answering(HelperOutput {
        code: Some(1),
        ..HelperOutput::default()
    });
    world.replies.lock().unwrap().push_back(Ok(json!(0)));
    assert!(game_running(&world.ctx(), WAZHACK.0, &folders(&world)).is_err());

    let world = World::answering(ok_reply(String::new()));
    world.replies.lock().unwrap().push_back(Ok(json!(0)));
    assert_eq!(
        game_running(&world.ctx(), WAZHACK.0, &[]),
        Err("no install folder to check".to_string())
    );
}

#[test]
fn game_running_on_windows_has_no_process_check() {
    let world = World::answering(ok_reply(String::new()));
    world.replies.lock().unwrap().push_back(Ok(json!(0)));
    let mut ctx = world.ctx();
    ctx.platform = "win32";
    assert_eq!(game_running(&ctx, WAZHACK.0, &[]), Ok(false));
}
