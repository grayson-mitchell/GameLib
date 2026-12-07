//! G-90.2-2-STALE (90.2-37): a Steam-registered game's update-available answer follows its ACF.
//!
//! A small world stands in for the ports. The ACF reads are the real poll crate's over a fake HOME's
//! `steamapps`, and the owner is a stand-in over the real `gamelib_steamlib::updates::decide` and
//! `needs_pics` with the cache rules of `UpdateCache::set` (the state, and the PICS time kept, set or
//! cleared), so what the pass decides is the production decision. The CM answers a scripted PICS reply
//! and counts every call. Nothing reaches the network, a process or the real profile (D-20).
//!
//! POSIX only. The fake HOME and its `steamapps` are POSIX paths, and the real poll crate reads the ACFs
//! under them; a Windows host spells them with `\` (90.2-38, CI).
#![cfg(unix)]

use std::collections::HashMap;
use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

use gamelib_core::clock::Clock;
use gamelib_core::shutdown::Shutdown;
use gamelib_depot::JobHost;
use gamelib_i18n::Catalog;
use gamelib_steaminstall::ports::{
    Acquired, Frontend, HelperOutput, HelperRun, InstallCm, InstallCtx, InstallPaths, JobRunner,
    LibOwner, Opener, PollOps, PromptAcks, SafetyOps, Sleeper,
};
use gamelib_steaminstall::update::{detect_updates, DetectArgs, UpdateSettings};
use gamelib_steaminstall::update_info::{get_update_info_with, InfoArgs};
use gamelib_steamlib::updates::{
    decide, needs_pics, PicsAt, PicsInput, UpdateKind, UpdateObservation, UpdateState,
    STEAM_UPDATE_PICS_TTL_MS,
};
use gamelib_steampoll::acf_state::AcfUpdateFields;
use serde_json::{json, Value};

const APP: &str = "264160";
const T0: u64 = 1_795_953_600_000;

fn locked<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// What the pgrep probe answers: `None` is a probe that could not run.
#[derive(Clone, Copy)]
enum Steam {
    NotRunning,
    Running,
    ProbeFails,
}

#[derive(Default)]
struct Cache {
    states: HashMap<String, UpdateState>,
    pics_at: HashMap<String, u64>,
}

struct World {
    home: tempfile::TempDir,
    cache: Mutex<Cache>,
    /// Whether the library entry says the app is installed.
    installed: Mutex<bool>,
    steam: Mutex<Steam>,
    /// `Some(build)`: PICS answers the public branch at `build`. `None`: PICS fails.
    pics_public: Mutex<Option<u64>>,
    pics_calls: Mutex<Vec<Vec<u32>>>,
    now: AtomicU64,
}

impl World {
    fn new() -> Arc<World> {
        let world = Arc::new(World {
            home: tempfile::tempdir().expect("a temp home"),
            cache: Mutex::new(Cache::default()),
            installed: Mutex::new(true),
            steam: Mutex::new(Steam::NotRunning),
            pics_public: Mutex::new(None),
            pics_calls: Mutex::new(Vec::new()),
            now: AtomicU64::new(T0),
        });
        let steamapps = world.root().join("Steam").join("steamapps");
        fs::create_dir_all(&steamapps).expect("steamapps");
        fs::write(
            steamapps.join("libraryfolders.vdf"),
            format!(
                "\"libraryfolders\"\n{{\n\t\"0\"\n\t{{\n\t\t\"path\"\t\t\"{}\"\n\t}}\n}}\n",
                world.root().join("Steam").display()
            ),
        )
        .expect("libraryfolders.vdf");
        world
    }

    fn root(&self) -> PathBuf {
        fs::canonicalize(self.home.path()).expect("canonical home")
    }

    /// The app's ACF as Steam writes it: `flags` is StateFlags, `target` is TargetBuildID.
    fn write_acf(&self, build: u64, target: u64, flags: u32) {
        let path = self
            .root()
            .join("Steam")
            .join("steamapps")
            .join(format!("appmanifest_{APP}.acf"));
        fs::write(
            path,
            format!(
                "\"AppState\"\n{{\n\t\"appid\"\t\t\"{APP}\"\n\t\"installdir\"\t\t\"WazHack\"\n\t\"StateFlags\"\t\t\"{flags}\"\n\t\"buildid\"\t\t\"{build}\"\n\t\"TargetBuildID\"\t\t\"{target}\"\n\t\"BytesToDownload\"\t\t\"0\"\n\t\"BytesDownloaded\"\t\t\"0\"\n\t\"AutoUpdateBehavior\"\t\t\"0\"\n}}\n"
            ),
        )
        .expect("write the ACF");
    }

    fn settings(&self) -> UpdateSettings {
        UpdateSettings {
            default_steam_path: self.root().join("Steam").to_string_lossy().into_owned(),
            steam_bottle: None,
        }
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

    fn pass(self: &Arc<World>) -> Value {
        detect_updates(
            &self.ctx(),
            &self.settings(),
            &DetectArgs {
                app_ids: None,
                force: false,
                timeout_ms: None,
                prefetched_bridge_acf: None,
            },
        )
    }

    fn advance_ms(&self, ms: u64) {
        self.now.fetch_add(ms, Ordering::SeqCst);
    }

    fn cached_state(&self) -> Option<String> {
        locked(&self.cache)
            .states
            .get(APP)
            .map(|s| serde_json::to_value(s).expect("state json")["state"].to_string())
    }

    fn pics_call_count(&self) -> usize {
        locked(&self.pics_calls).len()
    }

    fn set_steam(&self, steam: Steam) {
        *locked(&self.steam) = steam;
    }

    fn set_pics_public(&self, build: Option<u64>) {
        *locked(&self.pics_public) = build;
    }
}

/// The owner's wire observation as the production dispatcher decodes it.
fn observation(args: &Value) -> UpdateObservation {
    let kind = match args["kind"].as_str() {
        Some("bridge") => UpdateKind::Bridge,
        _ => UpdateKind::Registered,
    };
    let candidate = (!args["candidate"].is_null()).then(|| {
        serde_json::from_value::<AcfUpdateFields>(args["candidate"].clone()).expect("candidate")
    });
    let pics = match args["pics"]["outcome"].as_str() {
        Some("answer") => PicsInput::Answer {
            branches: args["pics"].get("branches").cloned(),
        },
        Some("timeout") => PicsInput::Timeout,
        Some("failed") => PicsInput::Failed,
        _ => PicsInput::NotAsked,
    };
    UpdateObservation {
        app_id: args["appId"].as_str().expect("appId").to_string(),
        kind,
        candidate,
        pics,
        steam_not_running: args["steamNotRunning"].as_bool().expect("steamNotRunning"),
        force: args["force"].as_bool().expect("force"),
        now_ms: args["nowMs"].as_u64().expect("nowMs"),
    }
}

impl LibOwner for World {
    fn op(&self, op: &str, args: Value) -> Result<Value, String> {
        let mut cache = locked(&self.cache);
        match op {
            "steamlib_update_needs_pics" => {
                let obs = observation(&args);
                let ask = needs_pics(
                    cache.states.get(&obs.app_id),
                    cache.pics_at.get(&obs.app_id).copied(),
                    &obs,
                    STEAM_UPDATE_PICS_TTL_MS,
                );
                Ok(json!({ "needsPics": ask }))
            }
            "steamlib_update_observe" => {
                let obs = observation(&args);
                let decision = decide(
                    cache.states.get(&obs.app_id),
                    cache.pics_at.get(&obs.app_id).copied(),
                    &obs,
                    STEAM_UPDATE_PICS_TTL_MS,
                );
                match decision.pics_at {
                    PicsAt::Keep => {}
                    PicsAt::Set(at) => {
                        cache.pics_at.insert(obs.app_id.clone(), at);
                    }
                    PicsAt::Clear => {
                        cache.pics_at.remove(&obs.app_id);
                    }
                }
                cache
                    .states
                    .insert(obs.app_id.clone(), decision.state.clone());
                Ok(json!({
                    "rev": 1,
                    "appId": obs.app_id,
                    "state": serde_json::to_value(&decision.state).expect("state json"),
                }))
            }
            "steamlib_update_invalidate" => {
                let app_id = args["appId"].as_str().expect("appId").to_string();
                cache.states.remove(&app_id);
                cache.pics_at.remove(&app_id);
                Ok(json!({ "rev": 1, "appId": app_id, "state": null }))
            }
            other => Err(format!("{other}: unused")),
        }
    }
    fn entry(&self, app_id: &str) -> Option<Value> {
        (app_id == APP).then(|| {
            json!({ "app_name": APP, "title": "WazHack", "is_installed": *locked(&self.installed) })
        })
    }
    fn app_ids(&self) -> Vec<String> {
        vec![APP.to_string()]
    }
    fn update_state(&self, app_id: &str) -> Option<Value> {
        locked(&self.cache)
            .states
            .get(app_id)
            .map(|s| serde_json::to_value(s).expect("state json"))
    }
}

impl PollOps for World {
    fn op(&self, op: &str, args: Value) -> Result<Value, String> {
        gamelib_steampoll::dispatch::dispatch(op, &[args])
    }
}

impl HelperRun for World {
    fn run(&self, _argv: Vec<String>, _timeout: Duration) -> HelperOutput {
        match *locked(&self.steam) {
            Steam::NotRunning => HelperOutput {
                code: Some(1),
                ..HelperOutput::default()
            },
            Steam::Running => HelperOutput {
                code: Some(0),
                stdout: "4242\n".to_string(),
                ..HelperOutput::default()
            },
            Steam::ProbeFails => HelperOutput::default(),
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
        apps: Vec<u32>,
        _packages: Vec<u32>,
        _incl_tokens: bool,
        _timeout: Option<Duration>,
    ) -> Result<Value, String> {
        locked(&self.pics_calls).push(apps.clone());
        let Some(build) = *locked(&self.pics_public) else {
            return Ok(json!({ "ok": false }));
        };
        let mut found = serde_json::Map::new();
        for app in apps {
            found.insert(
                app.to_string(),
                json!({ "appinfo": { "depots": { "branches": { "public": { "buildid": build.to_string() } } } } }),
            );
        }
        Ok(json!({ "ok": true, "result": { "apps": found } }))
    }
    fn ensure_client_ready(&self, _app_id: &str) -> Value {
        json!({ "status": "ready", "ready": true })
    }
    fn persisted_steam_id64(&self) -> Option<String> {
        None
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
        self.now.load(Ordering::SeqCst)
    }
}

/// The state words of a pass's answer.
fn words(states: &Value) -> Vec<String> {
    states
        .as_array()
        .expect("an array")
        .iter()
        .map(|s| s["state"].as_str().unwrap_or_default().to_string())
        .collect()
}

/// Puts the app in the stale state a PICS answer gives: installed 100, target 200, the ACF clean.
fn stale_by_pics(world: &Arc<World>) {
    world.write_acf(100, 100, 4);
    world.set_steam(Steam::NotRunning);
    world.set_pics_public(Some(200));
    assert_eq!(words(&world.pass()), ["stale"], "the setup is stale");
    assert_eq!(world.pics_call_count(), 1, "the setup asked PICS once");
}

#[test]
fn restored_acf_with_steam_running_detects_current() {
    let world = World::new();
    stale_by_pics(&world);

    // The ACF is restored to the target build while Mac Steam runs.
    world.write_acf(200, 0, 4);
    world.set_steam(Steam::Running);
    let answered = world.pass();

    assert_eq!(words(&answered), ["current"], "{answered}");
    assert_eq!(
        world.pics_call_count(),
        1,
        "no PICS call for a restored ACF"
    );
    assert_eq!(world.cached_state().as_deref(), Some("\"current\""));
}

#[test]
fn restored_acf_with_an_unreadable_steam_probe_detects_current() {
    let world = World::new();
    stale_by_pics(&world);

    world.write_acf(200, 0, 4);
    world.set_steam(Steam::ProbeFails);
    let answered = world.pass();

    assert_eq!(words(&answered), ["current"], "{answered}");
    assert_eq!(world.pics_call_count(), 1, "a failed probe asks no PICS");
    assert_eq!(world.cached_state().as_deref(), Some("\"current\""));
}

#[test]
fn restored_acf_with_steam_not_running_detects_current_without_pics() {
    let world = World::new();
    stale_by_pics(&world);

    // Past the PICS TTL, with Steam closed: the owner would ask PICS again for a build the ACF
    // already proves is the target.
    world.advance_ms(STEAM_UPDATE_PICS_TTL_MS + 60_000);
    world.write_acf(200, 0, 4);
    world.set_steam(Steam::NotRunning);
    let answered = world.pass();

    assert_eq!(words(&answered), ["current"], "{answered}");
    assert_eq!(
        world.pics_call_count(),
        1,
        "the ACF at the target costs no network"
    );
    assert_eq!(world.cached_state().as_deref(), Some("\"current\""));
}

#[test]
fn acf_still_behind_stays_stale() {
    // Steam closed, the ACF still at the old build: PICS says stale again, the badge stays.
    let world = World::new();
    stale_by_pics(&world);
    world.advance_ms(STEAM_UPDATE_PICS_TTL_MS + 60_000);
    assert_eq!(words(&world.pass()), ["stale"]);
    assert_eq!(world.cached_state().as_deref(), Some("\"stale\""));

    // Steam running with its update pending in the ACF: stale from the ACF alone.
    let world = World::new();
    stale_by_pics(&world);
    world.write_acf(100, 200, 4);
    world.set_steam(Steam::Running);
    assert_eq!(words(&world.pass()), ["stale"]);
    assert_eq!(world.cached_state().as_deref(), Some("\"stale\""));
}

#[test]
fn a_pending_marker_the_acf_no_longer_carries_does_not_keep_a_stale_state() {
    let world = World::new();
    // Stale from the ACF alone: build 100 with Steam's TargetBuildID 200 (the faked update).
    world.write_acf(100, 200, 4);
    world.set_steam(Steam::Running);
    assert_eq!(words(&world.pass()), ["stale"]);

    // Steam rewrote TargetBuildID to 0 and left the build. Steam is closed and PICS fails: the old
    // state held only because of the pending marker, which the ACF no longer carries.
    world.write_acf(100, 0, 4);
    world.set_steam(Steam::NotRunning);
    world.set_pics_public(None);
    let answered = world.pass();

    assert!(
        !words(&answered).iter().any(|w| w == "stale"),
        "no stale badge from a marker that is gone: {answered}"
    );
    assert_ne!(world.cached_state().as_deref(), Some("\"stale\""));
}

#[test]
fn restored_acf_get_update_info_answers_current_and_the_next_pass_agrees() {
    let world = World::new();
    stale_by_pics(&world);

    world.write_acf(200, 0, 4);
    world.set_steam(Steam::Running);
    let info = get_update_info_with(
        &world.ctx(),
        &world.settings(),
        &InfoArgs {
            app_id: APP.to_string(),
            compute_size: false,
        },
        &|| "job".to_string(),
    );
    assert_eq!(info["state"], json!("current"), "{info}");
    assert_eq!(world.cached_state().as_deref(), Some("\"current\""));

    // The next pass agrees, with no network.
    assert_eq!(words(&world.pass()), ["current"]);
    assert_eq!(world.pics_call_count(), 1, "no PICS read after the restore");
}

#[test]
fn a_cached_stale_state_the_pass_cannot_rederive_is_dropped_when_the_acf_is_at_the_target() {
    let world = World::new();
    stale_by_pics(&world);

    // The ACF reached the target, but the library no longer lists the game as installed, so the
    // pass has no candidate to re-derive: the page still must not answer stale.
    world.write_acf(200, 0, 4);
    world.set_steam(Steam::Running);
    *locked(&world.installed) = false;
    let info = get_update_info_with(
        &world.ctx(),
        &world.settings(),
        &InfoArgs {
            app_id: APP.to_string(),
            compute_size: false,
        },
        &|| "job".to_string(),
    );

    assert_eq!(info, Value::Null, "{info}");
    assert_eq!(world.cached_state(), None, "the cache agrees");
}

#[test]
fn get_update_info_for_a_game_still_behind_answers_stale() {
    let world = World::new();
    stale_by_pics(&world);

    // Nothing changed in the ACF: the cached state answers, with no network.
    world.set_steam(Steam::Running);
    let info = get_update_info_with(
        &world.ctx(),
        &world.settings(),
        &InfoArgs {
            app_id: APP.to_string(),
            compute_size: false,
        },
        &|| "job".to_string(),
    );
    assert_eq!(info["state"], json!("stale"), "{info}");
    assert_eq!(world.pics_call_count(), 1);
}
