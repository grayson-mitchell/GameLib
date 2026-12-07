//! The uninstall's running check (`delete::is_process_running_from_folder`) over process tables of every
//! size and every way a `ps` run can end (90.2-32, G-90.2-1-HELPER's uninstall half).
//!
//! A scripted [`HelperRun`] answers the `/bin/ps -A -ww -o args=` argv; no process is spawned and the
//! install folder lives under a fresh temp home (D-20: no real Steam, no real profile).
//!
//! POSIX only. The folder is a fake HOME under a temp dir, matched against `ps` lines with POSIX separators;
//! a Windows host spells it with `\`, and the running check answers `false` on win32 anyway (90.2-38, CI).
#![cfg(unix)]

use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use gamelib_core::clock::Clock;
use gamelib_core::shutdown::Shutdown;
use gamelib_depot::JobHost;
use gamelib_i18n::Catalog;
use gamelib_steaminstall::delete::is_process_running_from_folder;
use gamelib_steaminstall::ports::{
    Acquired, ExplainedOutput, Frontend, HelperFailure, HelperOutput, HelperRun, InstallCm,
    InstallCtx, InstallPaths, JobRunner, LibOwner, Opener, PollOps, PromptAcks, SafetyOps, Sleeper,
};
use serde_json::{json, Value};

/// A bare port set: every port but the helper refuses, the helper answers what the test scripted.
struct World {
    home: tempfile::TempDir,
    reply: Mutex<HelperOutput>,
    /// Why the scripted run has no code, when the test says (an explaining port).
    failure: Mutex<Option<HelperFailure>>,
}

impl World {
    fn answering(reply: HelperOutput) -> Arc<World> {
        Arc::new(World {
            home: tempfile::tempdir().expect("a temp home"),
            reply: Mutex::new(reply),
            failure: Mutex::new(None),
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
    fn op(&self, _op: &str, _args: Value) -> Result<Value, String> {
        Ok(Value::Null)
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
