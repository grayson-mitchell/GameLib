//! The uninstall's running check (`delete::is_process_running_from_folder`) over process tables of every
//! size and every way a `ps` run can end (90.2-32, G-90.2-1-HELPER's uninstall half).
//!
//! A scripted [`HelperRun`] answers the `/bin/ps -A -ww -o args=` argv; no process is spawned and the
//! install folder lives under a fresh temp home (D-20: no real Steam, no real profile).

use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use gamelib_core::clock::Clock;
use gamelib_core::shutdown::Shutdown;
use gamelib_depot::JobHost;
use gamelib_i18n::Catalog;
use gamelib_steaminstall::delete::is_process_running_from_folder;
use gamelib_steaminstall::ports::{
    Acquired, Frontend, HelperOutput, HelperRun, InstallCm, InstallCtx, InstallPaths, JobRunner,
    LibOwner, Opener, PollOps, PromptAcks, SafetyOps, Sleeper,
};
use serde_json::{json, Value};

/// A bare port set: every port but the helper refuses, the helper answers what the test scripted.
struct World {
    home: tempfile::TempDir,
    reply: Mutex<HelperOutput>,
}

impl World {
    fn answering(reply: HelperOutput) -> Arc<World> {
        Arc::new(World {
            home: tempfile::tempdir().expect("a temp home"),
            reply: Mutex::new(reply),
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
