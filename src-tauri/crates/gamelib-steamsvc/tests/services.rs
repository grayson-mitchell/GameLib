//! The services assembly (90-14): built over scripted ports, it shares one token cache and one trigger, answers the
//! boot probe through the shell-facing method, and holds one install slot.

mod common;

use std::path::{Path, PathBuf};
use std::sync::Arc;

use common::*;
use gamelib_core::shutdown::Shutdown;
use gamelib_engine::ctx::{EngineCtx, EnginePaths, Platform};
use gamelib_knownfix::ctx::KnownFixCtx;
use gamelib_steamlib::reconcile::{ReconcileInput, ReconcileReply};
use gamelib_steamlib::refresh::{RefreshInput, RefreshReply};
use gamelib_steamsvc::client_setup::{ClientPlatform, SteamPathSetting};
use gamelib_steamsvc::ports::{
    BridgeBackfill, Clock, HelperExit, Outcome, OwnerPort, PortFuture, SpawnPort, TokenSource,
};
use gamelib_steamsvc::refresh::RefreshHost;
use gamelib_steamsvc::services::{
    current, install, install_for_test, reset_for_test, ClientConfig, Services, ServicesConfig,
};
use gamelib_steamsvc::trigger::SteamAuthTrigger;
use gamelib_store::host::StoreHost;
use gamelib_store::json::Json;
use serde_json::json;

struct Fixed;

impl Clock for Fixed {
    fn now_ms(&self) -> u64 {
        BASE_MS
    }
}

struct NoOwner;

impl OwnerPort for NoOwner {
    fn apply_refresh(&self, _input: RefreshInput) -> Result<RefreshReply, String> {
        Err("not used".to_string())
    }
    fn reconcile(&self, _input: ReconcileInput) -> PortFuture<'_, ReconcileReply> {
        unreachable!("the services test never reconciles")
    }
    fn synced_at(&self) -> Option<u64> {
        None
    }
    fn game_ids(&self) -> Vec<String> {
        Vec::new()
    }
    fn games(&self) -> Vec<Json> {
        Vec::new()
    }
    fn metadata_store(&self, _app_id: &str) -> Option<Json> {
        None
    }
    fn verify_flipped_native(&self, _app_ids: Vec<String>) -> PortFuture<'_, ()> {
        Box::pin(async {})
    }
}

struct NoBackfill;

impl BridgeBackfill for NoBackfill {
    fn backfill(&self, _lease_id: u32, _app_ids: Vec<String>) -> PortFuture<'_, usize> {
        Box::pin(async { 0 })
    }
}

struct NoSpawn;

impl SpawnPort for NoSpawn {
    fn open_url(&self, _url: &str) -> Result<(), String> {
        Err("not used".to_string())
    }
    fn spawn_helper<'a>(
        &'a self,
        _program: &'a str,
        _argv: &'a [String],
    ) -> PortFuture<'a, Result<HelperExit, String>> {
        Box::pin(async { Err("not used".to_string()) })
    }
    fn download<'a>(
        &'a self,
        _url: &'a str,
        _dest: &'a Path,
        _progress: &'a (dyn Fn(u64, Option<u64>) + Send + Sync),
    ) -> PortFuture<'a, Result<(), String>> {
        Box::pin(async { Err("not used".to_string()) })
    }
}

fn known_fix_ctx(root: &Path) -> Arc<KnownFixCtx> {
    let engine = EngineCtx::new(
        Arc::new(StoreHost::new()),
        Arc::new(gamelib_core::clock::SystemClock),
        Platform::Mac,
        EnginePaths {
            app_folder: root.join("app"),
            user_data: root.join("app"),
            tools_path: root.join("app").join("tools"),
            user_home: root.to_path_buf(),
            temp: root.join("tmp"),
        },
        Shutdown::new(),
    );
    Arc::new(KnownFixCtx::new(
        Arc::new(engine),
        None,
        "https://relay.test",
        "0",
    ))
}

struct Rig {
    services: Arc<Services>,
    cm: Arc<ScriptedCm>,
    source: Arc<ScriptedTokenSource>,
    _config: Arc<RecordingConfig>,
}

fn rig(seed: serde_json::Value, token_entries: Vec<serde_json::Value>) -> Rig {
    let cm = Arc::new(ScriptedCm::new(Vec::new()));
    let source = Arc::new(ScriptedTokenSource::new(
        token_entries,
        tokio::time::Instant::now(),
    ));
    let config = Arc::new(RecordingConfig::seeded(Some(&seed)));
    let home: PathBuf = config.home().to_path_buf();
    let store_host = StoreHost::new();
    let metadata = store_host
        .open_cache(&home.join("store_cache"), "steam_metadata")
        .expect("metadata store");
    let steam_path: SteamPathSetting = Arc::new(|| None);
    let token_source: Arc<dyn TokenSource> = source.clone();
    let services = Arc::new(Services::new(ServicesConfig {
        cm: cm.clone(),
        config: config.clone(),
        token_source,
        clock: Arc::new(Fixed),
        sink: Arc::new(RecordingSink::new()),
        emitter: Arc::new(RecordingEmitter::new()),
        owner: Arc::new(NoOwner),
        backfill: Arc::new(NoBackfill),
        spawn: Arc::new(NoSpawn),
        app_folder: home.to_string_lossy().into_owned(),
        metadata,
        shutdown: Shutdown::new(),
        host: RefreshHost {
            is_mac: false,
            apple_silicon: false,
            mac_path_enabled: false,
            helper_path: None,
            known_fix: known_fix_ctx(&home),
        },
        client: ClientConfig {
            platform: ClientPlatform::Linux,
            home: home.clone(),
            support_dir: home.join("steam_store"),
            default_steam_path: steam_path,
        },
    }));
    Rig {
        services,
        cm,
        source,
        _config: config,
    }
}

fn signed_in() -> serde_json::Value {
    json!({ "isLoggedIn": true, "__internal__": { "gamelib": { "schemaVersion": 1 } } })
}

fn signed_out() -> serde_json::Value {
    json!({ "__internal__": { "gamelib": { "schemaVersion": 1 } } })
}

#[tokio::test(start_paused = true)]
async fn a_signed_out_account_probes_unknown_without_a_keychain_read() {
    let rig = rig(signed_out(), Vec::new());
    assert_eq!(rig.services.probe_credential().await, Outcome::Unknown);
    rig.source.finish().expect("no keyring read was made");
    rig.cm.finish().expect("no CM call was made");
    // Unknown is not a deliberate act: the probe notes nothing for a signed-out account.
    assert_eq!(rig.services.trigger.current_label(), "startup");
}

#[tokio::test(start_paused = true)]
async fn a_signed_in_account_probes_through_the_one_shared_token_cache() {
    let rig = rig(
        signed_in(),
        vec![json!({
            "op": "get", "slot": TOKEN_SLOT, "atMs": 0,
            "reply": "fake-refresh-token-0001"
        })],
    );
    assert_eq!(rig.services.probe_credential().await, Outcome::Healthy);
    // The second probe reads the shared cache: the scripted source holds no second entry.
    assert_eq!(rig.services.probe_credential().await, Outcome::Healthy);
    rig.source.finish().expect("exactly the one recorded read");
    assert_eq!(rig.services.trigger.current_label(), "boot-probe");
}

#[tokio::test(start_paused = true)]
async fn the_client_setup_answers_from_the_assembled_ports() {
    let rig = rig(signed_out(), Vec::new());
    let reply = rig.services.ensure_client_ready("730");
    assert_eq!(reply.to_wire()["ready"], json!(false));
}

#[tokio::test(start_paused = true)]
async fn a_note_through_the_services_reaches_the_shared_trigger() {
    let rig = rig(signed_out(), Vec::new());
    rig.services
        .note_auth_trigger(SteamAuthTrigger::UserInstall);
    assert_eq!(rig.services.trigger.current_label(), "user-install");
}

#[test]
fn the_slot_holds_one_services_and_a_test_may_replace_it() {
    // One test owns the process-wide slot in this binary.
    reset_for_test();
    assert!(current().is_none());
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_time()
        .build()
        .expect("runtime");
    let first = runtime.block_on(async { rig(signed_out(), Vec::new()).services });
    let second = runtime.block_on(async { rig(signed_out(), Vec::new()).services });
    assert!(install(first.clone()));
    assert!(!install(second.clone()), "the first install stays");
    assert!(Arc::ptr_eq(&current().expect("installed"), &first));
    install_for_test(second.clone());
    assert!(Arc::ptr_eq(&current().expect("replaced"), &second));
    reset_for_test();
    assert!(current().is_none());
}
