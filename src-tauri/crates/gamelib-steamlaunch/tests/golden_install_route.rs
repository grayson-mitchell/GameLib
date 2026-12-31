//! The install route (90.2-18) replayed end to end through `gamelib_steamlaunch::install_route`, over two
//! golden families:
//!
//! - **`route`, the `install-route` cases (90.2-03).** The oracle (`steamLaunchRoute.oracle.test.ts`) stubbed
//!   every terminal and recorded which one it reached. Here the install op runs for real against the
//!   scripted ports; the install crate's two terminals (`steaminstall_install`, `steaminstall_handoff`) are
//!   scripted terminals that answer `{ result: { status: 'done' } }` (no manifest, so no adoption tail) and
//!   record their arguments. Since 96.3-13 the bottled depot install and its forced-Windows mark are the
//!   op's own terminals (the depot terminal records them); only the bridge half the op answers for the TS is
//!   played the way the TS half plays it (the bridge install, its forced mark). The notice frame is the op's own
//!   too (96.3-13): a recorded notice case is a Rust answer `{ status: done, deferredToSetup: true }` with the frame sent.
//!   The step's `{ answer, metadata }` must equal the recording.
//! - **`adoption`, the `install-tail` cases (90.2-04).** The native depot install is a scripted terminal
//!   that answers the recorded depot reply (a done result with or without a manifest); everything around it
//!   (the auth trigger, the platform capture, the adoption tail, the delegated poll start) is the install
//!   op's own, so every recorded `rust` call, spawn and frame is checked, and so are the stored record and
//!   the page status afterwards.
//!
//! Cases replayed as documented deltas (97-04, `route/deltas.json`, the table [`DELTAS`]): [`expected_case`] derives
//! the expected step from the recording, never by hand, and an id in the table with no derivation panics. The
//! recorder was deleted in 90.2-25, so a case is never re-recorded. D-12 (97-04) made the win64-no-shim row answer the
//! bridge, so the one install case that reaches it, `route--install-prescreen-x64-no-shim-notice`, names the bridge in
//! its notice. No recorded install case reaches the failed-this-session row. 90.5-09 adds the uninstall case
//! `route--uninstall-refused-no-install-path`, which refuses with its own text instead of the out-of-known-roots one.
//!
//! The route world (the `steam_metadata` entries the owner reads and the route writes, the `seedKnownFix`
//! effect, the in-flight fetch, the Steam bottle facts and the prescreen lease) is the one
//! `golden_route.rs` models, for the same oracle. The catalog renders each error key as itself, as the
//! oracle's uninitialised i18next did.

mod common;

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::mpsc;
use std::sync::{Arc, Mutex, MutexGuard};
use std::thread::JoinHandle;
use std::time::{Duration, Instant, SystemTime};

use common::{
    build_ctx, golden_root, load_family_in, report, FakeHome, GoldenCase, GoldenStep, Scripted,
};
use gamelib_i18n::Catalog;
use gamelib_steamlaunch::adoption::{
    self, AcfParse, AdoptionHost, AdoptionState, SteamfilesAcfParse,
};
use gamelib_steamlaunch::direct::{KnownFixDrm, NoticeSeq, SteamBottle};
use gamelib_steamlaunch::enrich::{Enricher, KnownFixMacArch, MetadataWrite};
use gamelib_steamlaunch::install_route::{self, InstallAnswer, InstallHost};
use gamelib_steamlaunch::ports::{
    Clock, Frontend, GameSpawn, GameStarted, InstallOps, LaunchCtx, LaunchOwner, LaunchStore,
    LaunchStoreName, OnGameExit, PollOps, ProcSpawn, SpawnOutput, SpawnRequest, StoreEnrich,
};
use gamelib_steamlaunch::prod::SettingsSteamLibraries;
use gamelib_steamlaunch::route::{
    self, AuthLease, BottleMonitors, LeaseRelease, RouteHost, SteamBottleFacts,
};
use gamelib_steamlaunch::uninstall_route::{
    self, NativeRule, RemovalFacts, SteamInstall, UninstallAnswer,
};
use gamelib_steampoll::acf_state::AcfSource;
use serde_json::{json, Map, Value};

/// How long the pre-started fetch may take to reach its held store call.
const REST_LIMIT: Duration = Duration::from_secs(10);

/// The channel the enricher's sync indicator uses (the oracle's fetch sends none).
const SYNCING_CHANNEL: &str = "steamMetadataSyncing";

/// The `install-route` cases the `route` family holds, and the `install-tail` cases of `adoption`.
const INSTALL_ROUTE_CASES: usize = 21;
const INSTALL_TAIL_CASES: usize = 7;
/// The `uninstall-route` cases of `route`, and the `uninstall` cases of `adoption`.
const UNINSTALL_ROUTE_CASES: usize = 7;
const UNINSTALL_ADOPTION_CASES: usize = 3;

/// A `route` case replayed against a documented difference from the recording (`route/deltas.json`). The
/// recording stays as the TypeScript wrote it; [`expected_case`] derives what the replay expects from it.
struct Delta {
    id: &'static str,
    /// The plan whose reason in `deltas.json` names the difference.
    quick: &'static str,
}

/// The install-route and uninstall-route cases the replay expects differently from their recordings.
const DELTAS: &[Delta] = &[
    Delta {
        id: common::INSTALL_PRESCREEN_X64_NOTICE,
        quick: "97-04",
    },
    Delta {
        id: common::UNINSTALL_NO_INSTALL_PATH,
        quick: "90.5-09",
    },
    Delta {
        id: common::INSTALL_SETUP_FRAME_RESUME,
        quick: "261223-ujg",
    },
];

/// The one app every adoption case is about.
const ADOPTION_APP: &str = "900200";

/// The error keys the install op renders.
const CATALOG_KEYS: [&str; 3] = [
    route::ERROR_NOT_SIGNED_IN,
    route::ERROR_CROSSOVER_REQUIRED,
    install_route::ERROR_GENERIC,
];

fn locked<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|e| e.into_inner())
}

/// A catalog whose every key the op uses renders as itself (`<ns>:<key>`).
fn key_echo_catalog(home: &FakeHome) -> Catalog {
    let locales = home.path().join("locales");
    let mut namespaces: Map<String, Value> = Map::new();
    for full in CATALOG_KEYS {
        let (ns, key) = full.split_once(':').expect("a namespaced key");
        let mut node = namespaces
            .entry(ns.to_string())
            .or_insert_with(|| json!({}));
        let parts: Vec<&str> = key.split('.').collect();
        for part in &parts[..parts.len() - 1] {
            node = node
                .as_object_mut()
                .expect("a namespace node")
                .entry(part.to_string())
                .or_insert_with(|| json!({}));
        }
        node[parts[parts.len() - 1]] = json!(full);
    }
    let en = locales.join("en");
    fs::create_dir_all(&en).expect("create the catalog dir");
    for (ns, doc) in namespaces {
        fs::write(en.join(format!("{ns}.json")), doc.to_string()).expect("write a catalog");
    }
    Catalog::load(Path::new(&locales), "en")
}

/// The terminals a step reached, in order, and the whole arguments of each native removal.
#[derive(Default)]
struct Terminals {
    reached: Mutex<Vec<Value>>,
    removals: Mutex<Vec<Value>>,
}

impl Terminals {
    fn push(&self, name: &str, args: Value) {
        locked(&self.reached).push(json!({ "name": name, "args": args }));
    }

    fn take(&self) -> Vec<Value> {
        std::mem::take(&mut *locked(&self.reached))
    }

    fn take_removals(&self) -> Vec<Value> {
        std::mem::take(&mut *locked(&self.removals))
    }
}

/// How the depot install answers.
enum Depot {
    /// The route oracle's stub: done, no manifest. The terminal records the depot options.
    Stub,
    /// The adoption oracle's recorded depot reply. The terminal records the OS and that reply.
    Recorded(Value),
}

/// The install crate, with the depot install, the hand-off and the native removal as terminals; every
/// other op (resume, prescreen, the InstallApp helper request) is the recording's. The removal answers an
/// empty `ExecResult`, with `clearPendingAdoption` where the adoption oracle answered it.
struct TerminalInstall {
    inner: Arc<dyn InstallOps>,
    terminals: Arc<Terminals>,
    depot: Mutex<Depot>,
    clear_pending: bool,
}

impl InstallOps for TerminalInstall {
    fn op(&self, op: &str, args: Value) -> Result<Value, String> {
        match op {
            "steaminstall_install" => match &*locked(&self.depot) {
                Depot::Stub => {
                    self.terminals.push(
                        "depot",
                        json!({
                            "os": args["os"],
                            "targetSteamappsDirOverride": args["targetSteamappsDirOverride"],
                            "pollerSource": args["pollerSource"],
                        }),
                    );
                    Ok(json!({ "result": { "status": "done" } }))
                }
                Depot::Recorded(reply) => {
                    self.terminals
                        .push("depot", json!({ "os": args["os"], "reply": reply }));
                    Ok(reply.clone())
                }
            },
            "steaminstall_handoff" => {
                self.terminals.push(
                    "handoff",
                    json!({
                        "appId": args["appId"],
                        "experimentalInstallApp": args["experimentalInstallApp"],
                        "path": args.get("path").cloned().unwrap_or_else(|| json!("")),
                    }),
                );
                Ok(json!({ "result": { "status": "done" } }))
            }
            "steaminstall_uninstall_native" if args["mode"] == json!("bottle") => {
                // 96.3-11: the bottled uninstall is the install crate's `bottle` mode, no longer the TS half.
                self.terminals.push("bottle-uninstall", Value::Null);
                locked(&self.terminals.removals).push(args);
                Ok(json!({ "stdout": "", "stderr": "" }))
            }
            "steaminstall_uninstall_native" => {
                self.terminals
                    .push("native-uninstall", json!({ "mode": args["mode"] }));
                locked(&self.terminals.removals).push(args);
                let mut reply = json!({ "stdout": "", "stderr": "" });
                if self.clear_pending {
                    reply["clearPendingAdoption"] = json!(true);
                }
                Ok(reply)
            }
            _ => self.inner.op(op, args),
        }
    }
}

// ---------------------------------------------------------------------------------------------
// The route world (`steamLaunchRoute.oracle.test.ts` `routeWorld`, as `golden_route.rs` models it)
// ---------------------------------------------------------------------------------------------

/// The in-flight fetch the oracle seeded.
struct InFlight {
    app_id: String,
    lands_at: u64,
    entry: Value,
}

struct World {
    scripted: Arc<Scripted>,
    metadata: Mutex<Map<String, Value>>,
    fetch: Option<InFlight>,
    held: Mutex<Option<mpsc::Sender<Result<Value, String>>>>,
    fetch_thread: Mutex<Option<JoinHandle<()>>>,
    op_start: Mutex<u64>,
    local_fixes: PathBuf,
    bottle_ready: bool,
    crossover_installed: bool,
    monitor_phase: Option<String>,
    session_refusal: Option<String>,
    emits: Mutex<Vec<Value>>,
}

impl World {
    fn entry(&self, app_id: &str) -> Value {
        locked(&self.metadata)
            .get(app_id)
            .cloned()
            .unwrap_or(Value::Null)
    }

    fn land(&self) {
        let Some(tx) = locked(&self.held).take() else {
            return;
        };
        if let Some(fetch) = &self.fetch {
            locked(&self.metadata).insert(fetch.app_id.clone(), fetch.entry.clone());
        }
        let _ = tx.send(Err("world:landed".to_string()));
    }

    fn finish(&self) {
        if let Some(tx) = locked(&self.held).take() {
            let _ = tx.send(Err("world:case-over".to_string()));
        }
        if let Some(handle) = locked(&self.fetch_thread).take() {
            handle.join().expect("the in-flight fetch thread panicked");
        }
    }

    fn known_fix(&self, app_id: &str, key: &str) -> Result<Option<Value>, String> {
        let path = self.local_fixes.join(format!("{app_id}-steam.json"));
        let Ok(text) = fs::read_to_string(path) else {
            return Ok(None);
        };
        let parsed: Value = serde_json::from_str(&text).map_err(|e| e.to_string())?;
        Ok(parsed.get(key).cloned())
    }
}

struct WorldOwner(Arc<World>);

impl LaunchOwner for WorldOwner {
    fn op(&self, op: &str, args: Value) -> Result<Value, String> {
        if op == "steamlib_mac_arch" && args.get("op") == Some(&json!("seedKnownFix")) {
            let app_id = args
                .get("appId")
                .and_then(Value::as_str)
                .unwrap_or_default();
            let mut metadata = locked(&self.0.metadata);
            let existing = metadata.get(app_id).cloned();
            let seeded = existing
                .as_ref()
                .is_some_and(|e| e["mac_arch"] == "32" && e["mac_arch_source"] == "known-fix");
            if args.get("saysMac32") == Some(&Value::Bool(true)) {
                if !seeded {
                    let mut entry = existing.unwrap_or_else(
                        || json!({ "art_cover": "", "art_square": "", "extra": { "reqs": [] } }),
                    );
                    entry["mac_arch"] = json!("32");
                    entry["mac_arch_source"] = json!("known-fix");
                    metadata.insert(app_id.to_string(), entry);
                }
            } else if let Some(mut entry) = existing.filter(|e| {
                e["mac_arch_source"] == "known-fix" && e["mac_arch_verified"] != Value::Bool(true)
            }) {
                if let Some(object) = entry.as_object_mut() {
                    object.remove("mac_arch_source");
                    object.insert("mac_arch".into(), json!("unknown"));
                }
                metadata.insert(app_id.to_string(), entry);
            }
        }
        LaunchOwner::op(&*self.0.scripted, op, args)
    }

    fn entry(&self, app_id: &str) -> Option<Value> {
        self.0.scripted.entry(app_id)
    }

    fn metadata(&self, app_id: &str) -> Option<Value> {
        locked(&self.0.metadata).get(app_id).cloned()
    }

    fn bridge_failed(&self, app_id: &str) -> bool {
        self.0.scripted.bridge_failed(app_id)
    }

    fn running_bridged_app_id(&self) -> Result<u32, String> {
        self.0.scripted.running_bridged_app_id()
    }
}

struct WorldStore(Arc<World>);

impl LaunchStore for WorldStore {
    fn get(&self, store: LaunchStoreName, key: &str) -> Option<Value> {
        self.0.scripted.get(store, key)
    }

    fn set(&self, store: LaunchStoreName, key: &str, value: Value) -> Result<(), String> {
        self.0.scripted.set(store, key, value)
    }

    fn remove(&self, store: LaunchStoreName, key: &str) -> Result<bool, String> {
        self.0.scripted.remove(store, key)
    }

    fn keys(&self, store: LaunchStoreName) -> Vec<String> {
        self.0.scripted.keys(store)
    }

    fn global_settings(&self) -> Option<Value> {
        self.0.scripted.global_settings()
    }

    fn game_settings(&self, app_id: &str) -> Option<Value> {
        self.0.scripted.game_settings(app_id)
    }

    fn bridge_record(&self, app_id: &str) -> Option<Value> {
        locked(&self.0.metadata).get(app_id)?.get("bridge").cloned()
    }

    fn replace_bridge_record(&self, app_id: &str, record: Option<Value>) -> Result<bool, String> {
        let mut metadata = locked(&self.0.metadata);
        let Some(entry) = metadata.get_mut(app_id).and_then(Value::as_object_mut) else {
            return Ok(false);
        };
        match record {
            Some(record) => entry.insert("bridge".to_string(), record),
            None => entry.remove("bridge"),
        };
        Ok(true)
    }

    fn set_metadata_subkey(&self, app_id: &str, key: &str, value: Value) -> Result<bool, String> {
        let mut metadata = locked(&self.0.metadata);
        let Some(entry) = metadata.get_mut(app_id).and_then(Value::as_object_mut) else {
            return Ok(false);
        };
        entry.insert(key.to_string(), value);
        Ok(true)
    }
}

struct WorldEnrich(Arc<World>);

impl StoreEnrich for WorldEnrich {
    fn enrich(&self, _args: Value, _bound: Duration) -> Result<Value, String> {
        let (tx, rx) = mpsc::channel();
        *locked(&self.0.held) = Some(tx);
        rx.recv()
            .unwrap_or_else(|_| Err("world:held-dropped".to_string()))
    }
}

impl MetadataWrite for World {
    fn set_if_unchanged(
        &self,
        app_id: &str,
        expected: Option<&Value>,
        entry: Value,
        _now_ms: u64,
    ) -> Result<bool, String> {
        let mut metadata = locked(&self.metadata);
        if metadata.get(app_id) != expected {
            return Ok(false);
        }
        metadata.insert(app_id.to_string(), entry);
        Ok(true)
    }
}

struct WorldClock(Arc<World>);

impl Clock for WorldClock {
    fn now_ms(&self) -> u64 {
        self.0.scripted.now_ms()
    }

    fn sleep(&self, duration: Duration) -> bool {
        let slept = self.0.scripted.sleep(duration);
        if let Some(fetch) = &self.0.fetch {
            let start = *locked(&self.0.op_start);
            if self.now_ms().saturating_sub(start) >= fetch.lands_at {
                self.0.land();
            }
        }
        slept
    }
}

struct WorldFrontend(Arc<World>);

impl Frontend for WorldFrontend {
    fn emit(&self, channel: &str, payload: Value) {
        if channel != SYNCING_CHANNEL {
            let args = match &payload {
                Value::Array(args) => Value::Array(args.clone()),
                one => json!([one]),
            };
            locked(&self.0.emits).push(json!({ "channel": channel, "args": args }));
            self.0.scripted.emit(channel, payload);
        }
    }

    fn bus(&self, event: &str, payload: Value) {
        self.0.scripted.bus(event, payload);
    }
}

struct LocalFixes(Arc<World>);

impl KnownFixMacArch for LocalFixes {
    fn mac_arch(&self, app_id: &str) -> Result<Option<Value>, String> {
        self.0.known_fix(app_id, "macArch")
    }
}

impl KnownFixDrm for LocalFixes {
    fn drm(&self, app_id: &str) -> Result<Option<Value>, String> {
        self.0.known_fix(app_id, "drm")
    }
}

/// No stored Steam bottle name: the oracle stores no `wineCrossoverBottle`.
struct NoStoredBottle;

impl SteamBottle for NoStoredBottle {
    fn stored_name(&self) -> Option<String> {
        None
    }
}

struct WorldBottle(Arc<World>);

impl SteamBottleFacts for WorldBottle {
    fn is_ready(&self, _ctx: &LaunchCtx) -> bool {
        self.0.bottle_ready
    }

    fn crossover_installed(&self, _ctx: &LaunchCtx) -> bool {
        self.0.crossover_installed
    }

    fn wine_bin_hints(&self) -> Vec<String> {
        Vec::new()
    }

    fn wine_version(&self) -> Option<Value> {
        None
    }
}

impl BottleMonitors for WorldBottle {
    fn phase(&self, _app_id: &str) -> Option<String> {
        self.0.monitor_phase.clone()
    }
}

impl AuthLease for WorldBottle {
    fn acquire(&self, _reason: &str, _app_id: &str) -> Result<LeaseRelease, String> {
        match &self.0.session_refusal {
            Some(reason) => Err(reason.clone()),
            None => Ok(Box::new(|| {})),
        }
    }
}

/// The adoption host every replay builds: the case's signed-in note, the ACF parse (refused when the
/// oracle made it fail), the Steam libraries from `defaultSteamPath`.
fn adoption_host(case: &GoldenCase, home: &FakeHome) -> AdoptionHost {
    let steam_path = home.expand(&case.seed.config["settings"]["defaultSteamPath"]);
    let state = Arc::new(AdoptionState::new());
    if let Some(signed_in) = case.seed.bridge["signedIn"].as_bool() {
        state.set_signed_in(ADOPTION_APP, Some(signed_in));
    }
    AdoptionHost {
        state,
        notice_seq: Arc::new(NoticeSeq::new()),
        libraries: Arc::new(SettingsSteamLibraries::new(Box::new(move || {
            steam_path.as_str().map(str::to_string)
        }))),
        acf: Arc::new(CaseAcfParse {
            fails: case.seed.bridge["acfReadFails"] == Value::Bool(true),
        }),
        system_root: None,
    }
}

/// The ACF parse, refused when the oracle made its read fail.
struct CaseAcfParse {
    fails: bool,
}

impl AcfParse for CaseAcfParse {
    fn parse(&self, content: &[u8]) -> Result<(Option<u32>, String), String> {
        if self.fails {
            return Err("oracle: acf read fails".to_string());
        }
        SteamfilesAcfParse.parse(content)
    }
}

/// One route case's world, ctx and install host.
struct RouteReplay {
    world: Arc<World>,
    ctx: LaunchCtx,
    host: InstallHost,
    terminals: Arc<Terminals>,
    home: FakeHome,
}

impl RouteReplay {
    fn new(case: &GoldenCase) -> RouteReplay {
        let home = FakeHome::for_case(case);
        let scripted = Scripted::new(case, &home);
        let bridge = scripted.bridge().clone();
        let mut ctx = build_ctx(case, &scripted, &home);
        let fetch = bridge
            .get("metadataFetch")
            .filter(|f| f.is_object())
            .map(|f| InFlight {
                app_id: f["appId"].as_str().unwrap_or_default().to_string(),
                lands_at: f["landsAtMs"].as_u64().unwrap_or(u64::MAX),
                entry: home.expand(&f["entry"]),
            });
        let shim64_path = scripted
            .config()
            .pointer("/paths/builtBridgeShim64Path")
            .and_then(Value::as_str)
            .map(PathBuf::from)
            .unwrap_or_default();
        let world = Arc::new(World {
            scripted: scripted.clone(),
            metadata: Mutex::new(
                home.expand(&case.seed.metadata)
                    .as_object()
                    .cloned()
                    .unwrap_or_default(),
            ),
            fetch,
            held: Mutex::new(None),
            fetch_thread: Mutex::new(None),
            op_start: Mutex::new(0),
            local_fixes: ctx.paths.local_fixes.clone(),
            bottle_ready: bridge["bottleReady"] != Value::Bool(false),
            crossover_installed: bridge["crossoverInstalled"] != Value::Bool(false),
            monitor_phase: bridge["monitorPhase"].as_str().map(str::to_string),
            session_refusal: bridge["sessionRefusal"].as_str().map(str::to_string),
            emits: Mutex::new(Vec::new()),
        });
        let terminals = Arc::new(Terminals::default());
        ctx.owner = Arc::new(WorldOwner(world.clone()));
        ctx.store = Arc::new(WorldStore(world.clone()));
        ctx.enrich = Arc::new(WorldEnrich(world.clone()));
        ctx.clock = Arc::new(WorldClock(world.clone()));
        ctx.frontend = Arc::new(WorldFrontend(world.clone()));
        ctx.install = Arc::new(TerminalInstall {
            inner: scripted.clone(),
            terminals: terminals.clone(),
            depot: Mutex::new(Depot::Stub),
            clear_pending: false,
        });
        ctx.catalog = Arc::new(key_echo_catalog(&home));
        let enricher = Arc::new(Enricher::new(
            world.clone(),
            Arc::new(LocalFixes(world.clone())),
        ));
        let bottle = Arc::new(WorldBottle(world.clone()));
        let route_host = RouteHost {
            known_fix_drm: Arc::new(LocalFixes(world.clone())),
            steam_bottle: Arc::new(NoStoredBottle),
            bottle: bottle.clone(),
            monitors: bottle.clone(),
            lease: bottle,
            shim64_path,
        };
        let host = InstallHost {
            enricher,
            route: Arc::new(route_host),
            adoption: adoption_host(case, &home),
        };
        let replay = RouteReplay {
            world,
            ctx,
            host,
            terminals,
            home,
        };
        replay.start_in_flight_fetch();
        replay
    }

    fn start_in_flight_fetch(&self) {
        let Some(fetch) = &self.world.fetch else {
            return;
        };
        let enricher = self.host.enricher.clone();
        let ctx = self.ctx.clone();
        let app_id = fetch.app_id.clone();
        let current = ctx.owner.entry(&app_id).unwrap_or(Value::Null);
        let handle = std::thread::spawn(move || {
            enricher.fetch_metadata_if_needed(&ctx, &app_id, &current);
        });
        *locked(&self.world.fetch_thread) = Some(handle);
        let start = Instant::now();
        while locked(&self.world.held).is_none() {
            assert!(
                start.elapsed() < REST_LIMIT,
                "the in-flight fetch never reached its store call"
            );
            std::thread::sleep(Duration::from_millis(1));
        }
    }

    /// `markForcedWindowsViaBottle`, after a done, not-deferred forced-Windows terminal (the TS half).
    fn mark_forced(&self, app_id: &str) {
        let mut metadata = locked(&self.world.metadata);
        let entry = metadata.entry(app_id.to_string()).or_insert_with(
            || json!({ "art_cover": "", "art_square": "", "extra": { "reqs": [] } }),
        );
        entry["forcedWindowsViaBottle"] = json!(true);
    }

    /// `install(game, args)`: the Rust op, then the TS half for a bridge or notice answer (every bridge
    /// install the oracle stubbed answers done).
    fn install(&self, input: &Value) -> Result<Value, String> {
        *locked(&self.world.op_start) = self.ctx.clock.now_ms();
        locked(&self.world.emits).clear();
        let ctx = &self.ctx;
        let app_id = input["appId"].as_str().unwrap_or_default();
        let args = input.get("args").cloned().unwrap_or_else(|| json!({}));
        let answer = install_route::install(ctx, &self.host, app_id, &args);
        if answer.native_orphan() {
            return Err("no route case records a demoted native copy".to_string());
        }
        let done = json!({ "status": "done", "deferredToSetup": false });
        let (forced, own) = match answer {
            InstallAnswer::Done { result, .. } => {
                // The recording's flag is the override the route accepted. A done answer does not carry it; a
                // notice the op sent does (`forceWindowsViaBottle: true` in the payload, set only when forced).
                let notice_forced = locked(&self.world.emits).iter().any(|e| {
                    e["channel"] == route::NOTICE_CHANNEL
                        && e["args"][0]["forceWindowsViaBottle"] == Value::Bool(true)
                });
                (notice_forced, result)
            }
            InstallAnswer::Route { answer, .. } => {
                // The only answer left for the TS half is the bridge install (and, forced, its mark).
                let forced = answer.force_windows_via_bottle;
                if forced {
                    self.mark_forced(app_id);
                }
                self.terminals.push("bridge-install", Value::Null);
                (forced, done)
            }
        };
        let terminals = self.terminals.take();
        if terminals.len() > 1 {
            return Err(format!("more than one terminal ran: {terminals:?}"));
        }
        let emits = locked(&self.world.emits).clone();
        Ok(route_answer(
            terminals.into_iter().next(),
            emits,
            forced,
            own,
        ))
    }
}

/// The removal facts the TS would gather for `app_id` (`gatherRemovalFacts`): the native poll roots,
/// the bridge copy not authoritative, no other store's installs, the fake HOME protected.
fn removal_facts(ctx: &LaunchCtx, host: &InstallHost, app_id: &str) -> RemovalFacts {
    let roots =
        route::poll_roots(ctx, &host.route, app_id).unwrap_or_else(|| json!({ "steamRoot": "" }));
    RemovalFacts::from_value(&json!({
        "roots": roots,
        "bridgeAuthoritative": false,
        "knownInstalls": [],
        "protectedRoots": [ctx.paths.home.to_string_lossy()],
    }))
    .expect("the replay's removal facts decode")
}

/// Every native removal the step made carried exactly the appId, its mode and the facts.
fn check_removals(terminals: &Terminals, app_id: &str, facts: &RemovalFacts) -> Result<(), String> {
    for args in terminals.take_removals() {
        let mut expected = facts.to_inputs();
        expected.insert("appId".to_string(), json!(app_id));
        expected.insert("mode".to_string(), args["mode"].clone());
        if args != Value::Object(expected.clone()) {
            return Err(format!(
                "the native removal was sent {args}, not the facts {}",
                Value::Object(expected)
            ));
        }
    }
    Ok(())
}

impl RouteReplay {
    /// `uninstall(game, args)`: the Rust op with the facts, then the stubbed bridge removal for a bridge answer.
    /// The bottle removal (the stub's `bottle` mode) and the unprovisioned bottle's setup frame are Rust's.
    fn uninstall(&self, input: &Value) -> Result<Value, String> {
        *locked(&self.world.op_start) = self.ctx.clock.now_ms();
        locked(&self.world.emits).clear();
        let ctx = &self.ctx;
        let app_id = input["appId"].as_str().unwrap_or_default();
        let facts = removal_facts(ctx, &self.host, app_id);
        let own = match uninstall_route::uninstall(ctx, &self.host, app_id, &facts, false) {
            UninstallAnswer::Done(result) if result["refused"] == Value::Bool(true) => {
                // 96.3-11: the unprovisioned bottle's setup frame goes out from Rust, with its own answer.
                let setup = locked(&self.world.emits)
                    .iter()
                    .any(|e| e["channel"] == route::SETUP_CHANNEL);
                if setup {
                    assert_eq!(
                        result,
                        json!({ "stdout": "", "stderr": "", "refused": true }),
                        "the setup request answers a bare refusal"
                    );
                    json!({ "refused": true })
                } else {
                    json!({ "refused": true, "stderr": result["stderr"] })
                }
            }
            UninstallAnswer::Done(_) => json!({ "refused": false }),
            UninstallAnswer::Bridge { .. } => {
                self.terminals.push("bridge-uninstall", Value::Null);
                json!({ "refused": false })
            }
        };
        check_removals(&self.terminals, app_id, &facts)?;
        let terminals = self.terminals.take();
        if terminals.len() > 1 {
            return Err(format!("more than one terminal ran: {terminals:?}"));
        }
        let forced = route::is_forced_windows_via_bottle(
            ctx.platform == "darwin",
            ctx.owner.metadata(app_id).as_ref(),
        );
        let emits = locked(&self.world.emits).clone();
        Ok(route_answer(
            terminals.into_iter().next(),
            emits,
            forced,
            own,
        ))
    }
}

/// The oracle's `routeAnswer`: the terminal reached (or `null`), the notice sent, whether it deferred to
/// setup, and the Windows-via-bottle flag that routed it, with the op's own members over them.
fn route_answer(terminal: Option<Value>, emits: Vec<Value>, forced: bool, own: Value) -> Value {
    let notice = emits
        .iter()
        .find(|e| e["channel"] == route::NOTICE_CHANNEL)
        .map(|e| e["args"][0].clone())
        .unwrap_or(Value::Null);
    let setup = emits.iter().any(|e| e["channel"] == route::SETUP_CHANNEL);
    let route_name = match &terminal {
        Some(t) => t["name"].clone(),
        None if !notice.is_null() => json!("notice"),
        None if setup => json!("bottle-setup"),
        None => json!("none"),
    };
    let deferred = own["deferredToSetup"] == Value::Bool(true)
        || (setup && own["refused"] == Value::Bool(true));
    let mut answer = json!({
        "route": route_name,
        "forceWindowsViaBottle": forced,
        "notice": notice,
        "deferredToSetup": deferred,
        "terminal": terminal.unwrap_or(Value::Null),
    });
    if let (Some(answer), Some(own)) = (answer.as_object_mut(), own.as_object()) {
        for (k, v) in own {
            answer.insert(k.clone(), v.clone());
        }
    }
    answer
}

/// The case the replay expects: the case itself, except for a [`DELTAS`] case, derived from its recording
/// (see the module doc). A case in [`DELTAS`] with no derivation here panics.
fn expected_case(case: &GoldenCase) -> GoldenCase {
    let mut expected = case.clone();
    if DELTAS.iter().any(|d| d.id == case.case) {
        match case.case.as_str() {
            common::INSTALL_PRESCREEN_X64_NOTICE => {
                common::derive_install_prescreen_x64_notice(&mut expected)
            }
            common::UNINSTALL_NO_INSTALL_PATH => {
                common::derive_uninstall_no_install_path(&mut expected)
            }
            common::INSTALL_SETUP_FRAME_RESUME => {
                common::derive_install_setup_frame_resume(&mut expected)
            }
            other => panic!("{other} is in DELTAS but expected_case has no derivation for it"),
        }
    }
    expected
}

/// Replays one `route` case's `install-route` or `uninstall-route` steps (every other op is
/// `golden_route.rs`'s).
fn replay_route_case(recorded: &GoldenCase) -> Vec<String> {
    let case = &expected_case(recorded);
    let replay = RouteReplay::new(case);
    let scripted = &replay.world.scripted;
    let mut problems = Vec::new();
    for (i, step) in case.steps.iter().enumerate() {
        let at = format!("{} step {i} ({})", case.case, step.op);
        let input = replay.home.expand(&step.input);
        let answer = match step.op.as_str() {
            "install-route" => {
                scripted.begin(step);
                replay.install(&input)
            }
            "uninstall-route" => {
                scripted.begin(step);
                replay.uninstall(&input)
            }
            other => Err(format!("op {other} is not an install route op")),
        };
        match answer {
            Ok(answer) => {
                let metadata = input["appId"]
                    .as_str()
                    .map_or(Value::Null, |id| replay.world.entry(id));
                let got = replay
                    .home
                    .normalise(&json!({ "answer": answer, "metadata": metadata }));
                if got != step.result {
                    problems.push(format!(
                        "{at}: result recorded {}, the Rust answered {got}",
                        step.result
                    ));
                }
            }
            Err(problem) => problems.push(format!("{at}: {problem}")),
        }
        if let Err(lines) = scripted.finish() {
            problems.extend(lines.into_iter().map(|l| format!("{at}: {l}")));
        }
    }
    replay.world.finish();
    problems
}

// ---------------------------------------------------------------------------------------------
// The adoption world (`steamLaunchAdoption.oracle.test.ts`, the install tail)
// ---------------------------------------------------------------------------------------------

/// The known-fix layer and the metadata write of an adoption case: none, and never written (every
/// adoption case's platforms are captured, so no fetch runs).
struct NoFix;

impl KnownFixMacArch for NoFix {
    fn mac_arch(&self, _app_id: &str) -> Result<Option<Value>, String> {
        Ok(None)
    }
}

impl KnownFixDrm for NoFix {
    fn drm(&self, _app_id: &str) -> Result<Option<Value>, String> {
        Ok(None)
    }
}

impl MetadataWrite for NoFix {
    fn set_if_unchanged(
        &self,
        _app_id: &str,
        _expected: Option<&Value>,
        _entry: Value,
        _now_ms: u64,
    ) -> Result<bool, String> {
        Err("replay: no adoption case writes metadata".to_string())
    }
}

/// A provisioned Steam bottle with CrossOver, no live monitor, a lease always granted.
struct ReadyBottle;

impl SteamBottleFacts for ReadyBottle {
    fn is_ready(&self, _ctx: &LaunchCtx) -> bool {
        true
    }

    fn crossover_installed(&self, _ctx: &LaunchCtx) -> bool {
        true
    }

    fn wine_bin_hints(&self) -> Vec<String> {
        Vec::new()
    }

    fn wine_version(&self) -> Option<Value> {
        None
    }
}

impl BottleMonitors for ReadyBottle {
    fn phase(&self, _app_id: &str) -> Option<String> {
        None
    }
}

impl AuthLease for ReadyBottle {
    fn acquire(&self, _reason: &str, _app_id: &str) -> Result<LeaseRelease, String> {
        Ok(Box::new(|| {}))
    }
}

/// Gives every seed file the oracle's ACF mtime.
fn set_seed_mtimes(case: &GoldenCase, home: &FakeHome) {
    let Some(ms) = case.seed.stores.get("acfMtimeMs").and_then(Value::as_u64) else {
        return;
    };
    let when = SystemTime::UNIX_EPOCH + Duration::from_millis(ms);
    for relative in case.seed.files.keys() {
        let path = relative
            .split('/')
            .fold(home.path().to_path_buf(), |path, part| path.join(part));
        fs::File::options()
            .write(true)
            .open(&path)
            .and_then(|f| f.set_modified(when))
            .unwrap_or_else(|e| panic!("set the mtime of {relative}: {e}"));
    }
}

/// One adoption case's ctx and hosts.
struct AdoptionReplay {
    scripted: Arc<Scripted>,
    ctx: LaunchCtx,
    host: InstallHost,
    terminals: Arc<Terminals>,
    install: Arc<TerminalInstall>,
    home: FakeHome,
}

impl AdoptionReplay {
    fn new(case: &GoldenCase) -> AdoptionReplay {
        let home = FakeHome::for_case(case);
        set_seed_mtimes(case, &home);
        let scripted = Scripted::new(case, &home);
        let terminals = Arc::new(Terminals::default());
        let mut ctx = build_ctx(case, &scripted, &home);
        let install = Arc::new(TerminalInstall {
            inner: scripted.clone(),
            terminals: terminals.clone(),
            depot: Mutex::new(Depot::Stub),
            clear_pending: true,
        });
        ctx.install = install.clone();
        ctx.catalog = Arc::new(key_echo_catalog(&home));
        let bottle = Arc::new(ReadyBottle);
        let route_host = RouteHost {
            known_fix_drm: Arc::new(NoFix),
            steam_bottle: Arc::new(NoStoredBottle),
            bottle: bottle.clone(),
            monitors: bottle.clone(),
            lease: bottle,
            shim64_path: PathBuf::new(),
        };
        let host = InstallHost {
            enricher: Arc::new(Enricher::new(Arc::new(NoFix), Arc::new(NoFix))),
            route: Arc::new(route_host),
            adoption: adoption_host(case, &home),
        };
        AdoptionReplay {
            scripted,
            ctx,
            host,
            terminals,
            install,
            home,
        }
    }

    /// Compares what the step left against its `result`: the answer, the terminals, the stored record
    /// and the page status; then the recorded calls, spawns and frames.
    fn check(&self, at: &str, step: &GoldenStep, answer: &Value, problems: &mut Vec<String>) {
        let answer = self.home.normalise(answer);
        if answer != step.result["answer"] {
            problems.push(format!(
                "{at}: answer recorded {}, the Rust answered {answer}",
                step.result["answer"]
            ));
        }
        let made = self.home.normalise(&Value::Array(self.terminals.take()));
        if made != step.result["terminals"] {
            problems.push(format!(
                "{at}: terminals recorded {}, the Rust made {made}",
                step.result["terminals"]
            ));
        }
        let record = self.home.normalise(
            &self
                .scripted
                .store(LaunchStoreName::PendingAdoption)
                .get(ADOPTION_APP)
                .cloned()
                .unwrap_or(Value::Null),
        );
        if record != step.result["record"] {
            problems.push(format!(
                "{at}: record recorded {}, the Rust left {record}",
                step.result["record"]
            ));
        }
        let status =
            adoption::adoption_status(&self.ctx, &self.host.adoption, ADOPTION_APP).to_json();
        if status != step.result["status"] {
            problems.push(format!(
                "{at}: status recorded {}, the Rust left {status}",
                step.result["status"]
            ));
        }
        let slept: u64 = self
            .scripted
            .sleeps()
            .iter()
            .map(|d| d.as_millis() as u64)
            .sum();
        if slept != 0 {
            problems.push(format!(
                "{at}: the Rust slept {slept} ms; the op never waits"
            ));
        }
        if let Err(lines) = self.scripted.finish() {
            problems.extend(lines.into_iter().map(|l| format!("{at}: {l}")));
        }
    }
}

/// The recorded depot reply of an `install-tail` step (the terminal the oracle played).
fn recorded_depot_reply(step: &GoldenStep, home: &FakeHome) -> Value {
    let depot = step.result["terminals"]
        .as_array()
        .and_then(|t| t.iter().find(|t| t["name"] == "depot"))
        .cloned()
        .unwrap_or(Value::Null);
    home.expand(&depot["args"]["reply"])
}

/// Replays one `adoption` case's `install-tail` step through the whole install op.
fn replay_tail_case(case: &GoldenCase) -> Vec<String> {
    let replay = AdoptionReplay::new(case);
    let mut problems = Vec::new();
    for (i, step) in case.steps.iter().enumerate() {
        let at = format!("{} step {i} ({})", case.case, step.op);
        if step.op != "install-tail" {
            problems.push(format!("{at}: not an install-tail step"));
            continue;
        }
        *locked(&replay.install.depot) = Depot::Recorded(recorded_depot_reply(step, &replay.home));
        replay.scripted.begin(step);
        let app_id = step.input["appId"].as_str().unwrap_or(ADOPTION_APP);
        let answer = match install_route::install(&replay.ctx, &replay.host, app_id, &json!({})) {
            InstallAnswer::Done { result, .. } => result,
            other => json!({ "unexpected": other.to_json() }),
        };
        replay.check(&at, step, &answer, &mut problems);
    }
    problems
}

/// Replays one `adoption` case's `uninstall` step through the whole uninstall op (the setting off, so
/// the unadopted direct removal or the delegated one).
fn replay_uninstall_case(case: &GoldenCase) -> Vec<String> {
    let replay = AdoptionReplay::new(case);
    let mut problems = Vec::new();
    for (i, step) in case.steps.iter().enumerate() {
        let at = format!("{} step {i} ({})", case.case, step.op);
        if step.op != "uninstall" {
            problems.push(format!("{at}: not an uninstall step"));
            continue;
        }
        replay.scripted.begin(step);
        let app_id = step.input["appId"].as_str().unwrap_or(ADOPTION_APP);
        let facts = removal_facts(&replay.ctx, &replay.host, app_id);
        let answer =
            match uninstall_route::uninstall(&replay.ctx, &replay.host, app_id, &facts, false) {
                UninstallAnswer::Done(result) => result,
                other => json!({ "unexpected": other.to_json() }),
            };
        if let Err(problem) = check_removals(&replay.terminals, app_id, &facts) {
            problems.push(format!("{at}: {problem}"));
        }
        replay.check(&at, step, &answer, &mut problems);
    }
    problems
}

// ---------------------------------------------------------------------------------------------
// The tests
// ---------------------------------------------------------------------------------------------

fn route_cases(op: &str) -> Vec<GoldenCase> {
    let (cases, _) = load_family_in(&golden_root(), "route");
    cases
        .into_iter()
        .filter(|c| c.steps.iter().any(|s| s.op == op))
        .collect()
}

fn adoption_cases(prefix: &str) -> Vec<GoldenCase> {
    let (cases, _) = load_family_in(&golden_root(), "adoption");
    cases
        .into_iter()
        .filter(|c| c.case.starts_with(prefix))
        .collect()
}

/// Every [`DELTAS`] case is a recorded `install-route` or `uninstall-route` case with a reason in `route/deltas.json` that names its plan.
/// (`golden_route.rs` holds the other half: `deltas.json` names exactly the cases its own table replays.)
#[test]
fn every_install_route_delta_is_recorded_and_has_a_reason() {
    let text = fs::read_to_string(golden_root().join("route").join("deltas.json"))
        .expect("route/deltas.json exists");
    let deltas: Value = serde_json::from_str(&text).expect("deltas.json is JSON");
    let mut recorded = route_cases("install-route");
    recorded.extend(route_cases("uninstall-route"));
    for delta in DELTAS {
        let why = deltas[delta.id].as_str().unwrap_or_default();
        assert!(!why.trim().is_empty(), "{}: the reason is empty", delta.id);
        assert!(
            why.contains(delta.quick),
            "{}: the reason names no plan {}",
            delta.id,
            delta.quick
        );
        assert!(
            recorded.iter().any(|c| c.case == delta.id),
            "{}: no recorded install-route or uninstall-route case has this id",
            delta.id
        );
    }
}

/// The tracer: a native depot install with a manifest, Steam running and not adopted, so the tail
/// records and watches the pending adoption and the poll starts with `isNativeHandoff`.
#[test]
fn install_native_depot_with_the_adoption_tail() {
    let case = adoption_cases("adoption--install-tail-records-and-watches")
        .pop()
        .expect("the tracer case exists");
    let problems = replay_tail_case(&case);
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}

/// Every `install-route` case of the route family and every install-tail case of adoption.
#[test]
fn every_install_route_case_does_what_the_typescript_did() {
    let only = std::env::var("GOLDEN_CASE").ok();
    let wanted = |c: &GoldenCase| only.as_deref().is_none_or(|o| o == c.case);
    let mut problems = Vec::new();
    let mut compared = 0;
    let routes = route_cases("install-route");
    for case in routes.iter().filter(|c| wanted(c)) {
        problems.extend(replay_route_case(case));
        compared += 1;
    }
    let tails = adoption_cases("adoption--install-tail-");
    for case in tails.iter().filter(|c| wanted(c)) {
        problems.extend(replay_tail_case(case));
        compared += 1;
    }
    assert!(problems.is_empty(), "{}", problems.join("\n"));
    let floor = INSTALL_ROUTE_CASES + INSTALL_TAIL_CASES;
    if only.is_none() {
        assert_eq!(
            compared,
            routes.len() + tails.len(),
            "every install case ran"
        );
        assert!(
            compared >= floor,
            "the install cases fell below the floor: {compared} < {floor}"
        );
    }
    report("install_route", compared, floor);
}

/// Every `uninstall-route` case of the route family and every uninstall case of adoption.
#[test]
fn every_uninstall_route_case_does_what_the_typescript_did() {
    let only = std::env::var("GOLDEN_CASE").ok();
    let wanted = |c: &GoldenCase| only.as_deref().is_none_or(|o| o == c.case);
    let mut problems = Vec::new();
    let mut compared = 0;
    let routes = route_cases("uninstall-route");
    for case in routes.iter().filter(|c| wanted(c)) {
        problems.extend(replay_route_case(case));
        compared += 1;
    }
    let unadopted = adoption_cases("adoption--uninstall-");
    for case in unadopted.iter().filter(|c| wanted(c)) {
        problems.extend(replay_uninstall_case(case));
        compared += 1;
    }
    assert!(problems.is_empty(), "{}", problems.join("\n"));
    let floor = UNINSTALL_ROUTE_CASES + UNINSTALL_ADOPTION_CASES;
    if only.is_none() {
        assert_eq!(
            compared,
            routes.len() + unadopted.len(),
            "every uninstall case ran"
        );
        assert!(
            compared >= floor,
            "the uninstall cases fell below the floor: {compared} < {floor}"
        );
    }
    report("install_route uninstall", compared, floor);
}

/// 96.3-11: the unprovisioned bottle's setup request is Rust's. The `uninstall_bottle` family of
/// `gamelib-steaminstall` recorded `requestBottleSetupForUninstall`; the Rust arm sends that frame (the app id
/// the route case uninstalls) and answers that `ExecResult`.
#[test]
fn the_unprovisioned_bottle_setup_request_matches_the_bottle_uninstall_recording() {
    let recorded_path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../gamelib-steaminstall/tests/fixtures/golden/uninstall_bottle")
        .join("uninstall_bottle--unprovisioned-requests-setup.json");
    let text =
        fs::read_to_string(&recorded_path).expect("the bottle family records the setup request");
    let recorded: Value = serde_json::from_str(&text).expect("the recording is JSON");
    let step = &recorded["steps"][0];
    assert_eq!(step["op"], json!("setupRequest"));
    let recorded_frames: Vec<&Value> = step["emits"]
        .as_array()
        .expect("emits")
        .iter()
        .filter(|e| e["channel"] == json!(route::SETUP_CHANNEL))
        .collect();
    assert_eq!(recorded_frames.len(), 1, "one setup frame is recorded");
    assert_eq!(
        recorded_frames[0]["args"].as_array().map(Vec::len),
        Some(1),
        "the recorded frame has the one argument"
    );
    assert_eq!(
        recorded_frames[0]["args"][0].as_object().map(Map::len),
        Some(1),
        "and the one member, the appName"
    );

    let case = route_cases("uninstall-route")
        .into_iter()
        .find(|c| c.case == "route--uninstall-bottle-not-ready-setup")
        .expect("the not-ready route case is recorded");
    let replay = RouteReplay::new(&case);
    let route_step = &case.steps[0];
    let input = replay.home.expand(&route_step.input);
    let app_id = input["appId"].as_str().unwrap_or_default();
    replay.world.scripted.begin(route_step);
    *locked(&replay.world.op_start) = replay.ctx.clock.now_ms();
    locked(&replay.world.emits).clear();
    let facts = removal_facts(&replay.ctx, &replay.host, app_id);
    let answer = uninstall_route::uninstall(&replay.ctx, &replay.host, app_id, &facts, false);

    assert_eq!(
        answer,
        UninstallAnswer::Done(step["result"]["result"].clone()),
        "the Rust answers the recorded ExecResult"
    );
    let sent: Vec<Value> = locked(&replay.world.emits)
        .iter()
        .filter(|e| e["channel"] == route::SETUP_CHANNEL)
        .cloned()
        .collect();
    assert_eq!(sent.len(), 1, "one setup frame is sent");
    assert_eq!(
        sent[0]["args"],
        json!([{ "appName": app_id }]),
        "the frame carries the appName only, as recorded"
    );
}

// ---------------------------------------------------------------------------------------------
// The native rule (quick 261228-ue7): who removes a game in a native Steam library
// ---------------------------------------------------------------------------------------------

/// What the scripted process probe says about the Steam client.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Steam {
    Running,
    Closed,
    TimedOut,
    NotRun,
}

const STEAM_STATES: [Steam; 3] = [Steam::Running, Steam::Closed, Steam::TimedOut];

/// The pending-adoption record of the game, and what the adoption read says about it.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Record {
    None,
    NeverAdopted,
    Adopted,
    /// A record whose adoption read fails.
    Unreadable,
}

/// The process probe: `tasklist` on `win32`, `pgrep` elsewhere. Every spawn is recorded.
struct Probe {
    steam: Steam,
    argv: Mutex<Vec<Vec<String>>>,
}

impl ProcSpawn for Probe {
    fn spawn(&self, req: SpawnRequest) -> SpawnOutput {
        let tasklist = req.argv[0].ends_with("tasklist.exe");
        locked(&self.argv).push(req.argv);
        let exited = |code: i32, stdout: &str| SpawnOutput {
            code: Some(code),
            stdout: stdout.to_string(),
            ..SpawnOutput::default()
        };
        match (self.steam, tasklist) {
            (Steam::Running, true) => {
                exited(0, "\"steam.exe\",\"4242\",\"Console\",\"1\",\"100 K\"\r\n")
            }
            (Steam::Running, false) => exited(0, "4242\n"),
            (Steam::Closed, true) => exited(
                0,
                "INFO: No tasks are running which match the specified criteria.\r\n",
            ),
            (Steam::Closed, false) => exited(1, ""),
            (Steam::TimedOut, _) => SpawnOutput {
                timed_out: true,
                ..SpawnOutput::default()
            },
            (Steam::NotRun, _) => SpawnOutput {
                stderr: "steamlaunch:spawn-failed".to_string(),
                ..SpawnOutput::default()
            },
        }
    }

    fn spawn_game(&self, _game: GameSpawn, _on_exit: OnGameExit) -> Result<GameStarted, String> {
        Err("no game starts in an uninstall".to_string())
    }
}

/// The adoption read and the ACF state of the one installed game.
struct AdoptionPoll {
    steam: Steam,
    record: Record,
    install_path: String,
}

impl PollOps for AdoptionPoll {
    fn op(&self, op: &str, _args: Value) -> Result<Value, String> {
        match op {
            "steampoll_adoption_read" if self.record != Record::Unreadable => Ok(json!({
                "adopted": self.record == Record::Adopted,
                "signedIn": true,
                "steamRunning": self.steam != Steam::Closed,
                "helperState": null,
                "evidence": null,
            })),
            "steampoll_acf_read_state" => Ok(json!({
                "state": "installed",
                "stateFlags": 4,
                "installPath": self.install_path,
                "sizeOnDisk": "0",
                "buildid": "100",
            })),
            other => Err(format!("scripted:{other}")),
        }
    }
}

/// One game in a native library on `platform`, with the setting, Steam and the record as given.
fn rule_world(
    platform: &str,
    setting: bool,
    steam: Steam,
    record: Record,
) -> (AdoptionReplay, Arc<Probe>) {
    let mut case = adoption_cases("adoption--uninstall-unadopted-removes-directly")
        .pop()
        .expect("the unadopted case is recorded");
    case.platform = platform.to_string();
    case.seed.config["settings"]["enableSteamNativeDelete"] = json!(setting);
    if record == Record::None {
        case.seed
            .stores
            .insert("steamPendingAdoption".to_string(), json!({}));
    }
    let mut replay = AdoptionReplay::new(&case);
    let probe = Arc::new(Probe {
        steam,
        argv: Mutex::new(Vec::new()),
    });
    let library = replay.home.expand(&case.seed.library);
    replay.ctx.spawner = probe.clone();
    replay.ctx.poll = Arc::new(AdoptionPoll {
        steam,
        record,
        install_path: library[ADOPTION_APP]["install"]["install_path"]
            .as_str()
            .expect("an install path")
            .to_string(),
    });
    (replay, probe)
}

/// The mode of the one removal the uninstall sends, with the facts unchanged beside it.
fn removal_mode(replay: &AdoptionReplay, confirmed: bool) -> String {
    let facts = removal_facts(&replay.ctx, &replay.host, ADOPTION_APP);
    let answer =
        uninstall_route::uninstall(&replay.ctx, &replay.host, ADOPTION_APP, &facts, confirmed);
    assert!(matches!(answer, UninstallAnswer::Done(_)), "{answer:?}");
    let removals = replay.terminals.take_removals();
    assert_eq!(removals.len(), 1, "one removal is sent: {removals:?}");
    let mode = removals[0]["mode"].as_str().expect("a mode").to_string();
    let mut expected = facts.to_inputs();
    expected.insert("appId".to_string(), json!(ADOPTION_APP));
    expected.insert("mode".to_string(), json!(mode));
    assert_eq!(removals[0], Value::Object(expected));
    mode
}

#[test]
fn the_native_rule_on_windows_and_linux_is_gamelib_only_with_steam_closed() {
    for platform in ["win32", "linux"] {
        for (steam, record, rule) in [
            (Steam::Closed, Record::None, NativeRule::GameLib),
            (Steam::Closed, Record::NeverAdopted, NativeRule::GameLib),
            (Steam::Running, Record::None, NativeRule::Steam),
            (
                Steam::Running,
                Record::NeverAdopted,
                NativeRule::UnadoptedOrSteam,
            ),
            (Steam::TimedOut, Record::None, NativeRule::Steam),
            (
                Steam::TimedOut,
                Record::NeverAdopted,
                NativeRule::UnadoptedOrSteam,
            ),
            (Steam::NotRun, Record::None, NativeRule::Steam),
            (
                Steam::NotRun,
                Record::NeverAdopted,
                NativeRule::UnadoptedOrSteam,
            ),
        ] {
            let at = format!("{platform} {steam:?} {record:?}");
            let (replay, probe) = rule_world(platform, true, steam, record);
            let got = uninstall_route::native_rule(
                &replay.ctx,
                &replay.host.adoption,
                ADOPTION_APP,
                true,
            );
            assert_eq!(got, rule, "{at}");
            assert_eq!(locked(&probe.argv).len(), 1, "{at}: one probe");

            let (replay, probe) = rule_world(platform, false, steam, record);
            let got = uninstall_route::native_rule(
                &replay.ctx,
                &replay.host.adoption,
                ADOPTION_APP,
                false,
            );
            let off = if record == Record::None {
                NativeRule::Steam
            } else {
                NativeRule::UnadoptedOrSteam
            };
            assert_eq!(got, off, "{at}, setting off");
            assert!(locked(&probe.argv).is_empty(), "{at}: the setting is off");
        }
    }
}

#[test]
fn the_native_rule_on_macos_follows_the_setting_and_starts_no_process() {
    for (setting, record, rule) in [
        (true, Record::None, NativeRule::GameLib),
        (true, Record::NeverAdopted, NativeRule::GameLib),
        (false, Record::None, NativeRule::Steam),
        (false, Record::NeverAdopted, NativeRule::UnadoptedOrSteam),
    ] {
        let (replay, probe) = rule_world("darwin", setting, Steam::Running, record);
        let got =
            uninstall_route::native_rule(&replay.ctx, &replay.host.adoption, ADOPTION_APP, setting);
        assert_eq!(got, rule, "{setting} {record:?}");
        assert!(locked(&probe.argv).is_empty(), "{setting} {record:?}");
    }
}

// ---------------------------------------------------------------------------------------------
// The one list of a title's Steam installs (quick 261230-l5r)
// ---------------------------------------------------------------------------------------------

/// Answers the two ACF reads [`uninstall_route::steam_installs`] makes, the shared-folder question keyed by
/// the `steamapps` folder asked about. Every other op is refused.
struct CopiesPoll {
    copies: Result<Value, String>,
    others: Vec<(String, Result<Value, String>)>,
    calls: Mutex<Vec<(String, Value)>>,
}

impl PollOps for CopiesPoll {
    fn op(&self, op: &str, args: Value) -> Result<Value, String> {
        locked(&self.calls).push((op.to_string(), args.clone()));
        match op {
            "steampoll_acf_enumerate_copies" => self.copies.clone(),
            "steampoll_acf_find_other_manifests" => {
                let dir = args["steamappsDir"].as_str().unwrap_or_default();
                self.others
                    .iter()
                    .find(|(asked, _)| asked == dir)
                    .map_or_else(|| Ok(json!([])), |(_, answer)| answer.clone())
            }
            other => Err(format!("scripted:{other}")),
        }
    }
}

/// The three `steamapps` folders of the rule world's profile, in the order the sources are listed.
fn steamapps_dirs(home: &Path) -> [PathBuf; 3] {
    let in_bottle = |name: &str| {
        gamelib_steaminstall::bridge_facts::bottle_dir(home, name)
            .join("drive_c")
            .join("Program Files (x86)")
            .join("Steam")
            .join("steamapps")
    };
    [
        home.join("Library/Application Support/Steam/steamapps"),
        in_bottle("GameLibSteam"),
        in_bottle(&format!("GameLibSteamBridge-{ADOPTION_APP}")),
    ]
}

fn copy_of(source: &str, path: &Path) -> Value {
    json!({ "source": source, "installPath": path.to_string_lossy(), "sizeOnDisk": "0" })
}

/// The install folder `Game` of the source's library.
fn game_folder(home: &Path, source: usize) -> PathBuf {
    steamapps_dirs(home)[source].join("common").join("Game")
}

/// The three installs as the enumeration answers them.
fn three_copies(home: &Path) -> Value {
    json!([
        copy_of("native", &game_folder(home, 0)),
        copy_of("bottle", &game_folder(home, 1)),
        copy_of("bridge", &game_folder(home, 2)),
    ])
}

/// The rule world over a scripted enumeration.
fn installs_world(
    platform: &str,
    setting: bool,
    record: Record,
    copies: impl FnOnce(&Path) -> Result<Value, String>,
    others: impl FnOnce(&Path) -> Vec<(String, Result<Value, String>)>,
) -> (AdoptionReplay, Arc<Probe>, Arc<CopiesPoll>) {
    let (mut replay, probe) = rule_world(platform, setting, Steam::Running, record);
    let poll = Arc::new(CopiesPoll {
        copies: copies(replay.home.path()),
        others: others(replay.home.path()),
        calls: Mutex::new(Vec::new()),
    });
    replay.ctx.poll = poll.clone();
    (replay, probe, poll)
}

fn listed(replay: &AdoptionReplay) -> Option<Vec<SteamInstall>> {
    uninstall_route::steam_installs(&replay.ctx, &replay.host, ADOPTION_APP)
}

fn steamapps_text(home: &Path, source: usize) -> String {
    steamapps_dirs(home)[source].to_string_lossy().into_owned()
}

fn sources_of(installs: &[SteamInstall]) -> Vec<AcfSource> {
    installs.iter().map(|install| install.source).collect()
}

#[test]
fn the_steam_installs_are_listed_in_order_and_only_the_own_bridge_bottle_goes() {
    let (replay, probe, poll) = installs_world(
        "darwin",
        true,
        Record::None,
        |home| Ok(three_copies(home)),
        |_| Vec::new(),
    );
    let home = replay.home.path().to_path_buf();
    let installs = listed(&replay).expect("a readable list");
    assert_eq!(
        sources_of(&installs),
        [AcfSource::Native, AcfSource::Bottle, AcfSource::Bridge]
    );
    for (i, install) in installs.iter().enumerate() {
        assert_eq!(
            install.install_path,
            game_folder(&home, i).to_string_lossy()
        );
        assert!(!install.folder_shared, "{i}");
        assert!(!install.steam_asks, "{i}");
    }
    let bottles: Vec<Option<&str>> = installs.iter().map(|i| i.bottle.as_deref()).collect();
    assert_eq!(bottles, [None, None, Some("GameLibSteamBridge-900200")]);
    // The shared-folder question names the library two levels up, the folder and the app.
    let asked: Vec<Value> = locked(&poll.calls)
        .iter()
        .filter(|(op, _)| op == "steampoll_acf_find_other_manifests")
        .map(|(_, args)| args.clone())
        .collect();
    let expected: Vec<Value> = (0..3)
        .map(|i| {
            json!({
                "steamappsDir": steamapps_text(&home, i),
                "installdir": "Game",
                "appId": ADOPTION_APP,
            })
        })
        .collect();
    assert_eq!(asked, expected);
    assert!(locked(&probe.argv).is_empty(), "macOS starts no process");
    // The wire shape.
    assert_eq!(
        serde_json::to_value(&installs[2]).expect("serialises"),
        json!({
            "source": "bridge",
            "installPath": game_folder(&home, 2).to_string_lossy(),
            "bottle": "GameLibSteamBridge-900200",
            "bottleContents": { "found": [], "complete": true },
            "folderShared": false,
            "steamAsks": false,
        })
    );
    assert!(
        !format!("{:?}", installs[2]).contains("common"),
        "the Debug form holds no path (T-28-04)"
    );
}

/// quick 261231-cdj: the entry whose bottle goes says what else that bottle holds; no other entry says anything.
#[test]
fn the_bridge_install_says_what_its_bottle_holds_beyond_the_game() {
    let (replay, _, _) = installs_world(
        "darwin",
        true,
        Record::None,
        |home| Ok(three_copies(home)),
        |_| Vec::new(),
    );
    let drive_c = gamelib_steaminstall::bridge_facts::bottle_dir(
        replay.home.path(),
        "GameLibSteamBridge-900200",
    )
    .join("drive_c");
    std::fs::create_dir_all(drive_c.join("Games")).expect("a folder in the bottle");
    std::fs::write(drive_c.join("Games/a"), "x").expect("a file in it");
    let installs = listed(&replay).expect("a readable list");
    let found: Vec<Option<Vec<String>>> = installs
        .iter()
        .map(|i| i.bottle_contents.as_ref().map(|c| c.found.clone()))
        .collect();
    assert_eq!(found, [None, None, Some(vec!["drive_c/Games".to_string()])]);
    assert!(!format!("{:?}", installs[2]).contains("Games"));
}

#[test]
fn a_shared_folder_takes_no_bottle_with_it() {
    let (replay, _, _) = installs_world(
        "darwin",
        true,
        Record::None,
        |home| Ok(three_copies(home)),
        |home| {
            vec![
                (steamapps_text(home, 0), Ok(json!(["70"]))),
                (steamapps_text(home, 2), Ok(json!(["70"]))),
            ]
        },
    );
    let installs = listed(&replay).expect("a readable list");
    let shared: Vec<bool> = installs.iter().map(|i| i.folder_shared).collect();
    assert_eq!(shared, [true, false, true]);
    assert_eq!(installs[2].bottle, None);
}

#[test]
fn a_bridge_install_outside_its_own_bottle_takes_no_bottle_with_it() {
    let elsewhere: [fn(&Path) -> PathBuf; 4] = [
        // Another bottle whose name starts with this one's.
        |home| {
            gamelib_steaminstall::bridge_facts::bottle_dir(home, "GameLibSteamBridge-9002001")
                .join("drive_c/Steam/steamapps/common/Game")
        },
        // The shared Steam bottle.
        |home| game_folder(home, 1),
        // The native library.
        |home| game_folder(home, 0),
        // A path that climbs out of the own bottle.
        |home| {
            gamelib_steaminstall::bridge_facts::bottle_dir(home, "GameLibSteamBridge-900200")
                .join("../Other/steamapps/common/Game")
        },
    ];
    for path in elsewhere {
        let (replay, _, _) = installs_world(
            "darwin",
            true,
            Record::None,
            |home| Ok(json!([copy_of("bridge", &path(home))])),
            |_| Vec::new(),
        );
        let installs = listed(&replay).expect("a readable list");
        assert_eq!(installs.len(), 1);
        assert_eq!(installs[0].bottle, None, "{}", installs[0].install_path);
    }
}

#[test]
fn steam_asks_only_for_a_native_install_that_steam_removes() {
    for (setting, record, asks) in [
        (false, Record::None, true),
        (false, Record::NeverAdopted, false),
        (true, Record::None, false),
        (true, Record::NeverAdopted, false),
    ] {
        let (replay, probe, _) = installs_world(
            "darwin",
            setting,
            record,
            |home| Ok(three_copies(home)),
            |_| Vec::new(),
        );
        let installs = listed(&replay).expect("a readable list");
        let got: Vec<bool> = installs.iter().map(|i| i.steam_asks).collect();
        assert_eq!(got, [asks, false, false], "{setting} {record:?}");
        assert!(locked(&probe.argv).is_empty(), "{setting} {record:?}");
    }
}

#[test]
fn an_unreadable_enumeration_is_no_list_and_an_unreadable_entry_is_left_out() {
    for copies in [
        Err("poll:down".to_string()),
        Ok(json!({ "copies": [] })),
        Ok(Value::Null),
    ] {
        let (replay, _, _) =
            installs_world("darwin", true, Record::None, |_| copies, |_| Vec::new());
        assert_eq!(listed(&replay), None);
    }
    for answer in [
        Err("poll:down".to_string()),
        Ok(json!("no")),
        Ok(Value::Null),
    ] {
        let (replay, _, _) = installs_world(
            "darwin",
            true,
            Record::None,
            |home| Ok(three_copies(home)),
            |home| vec![(steamapps_text(home, 1), answer)],
        );
        let installs = listed(&replay).expect("a readable list");
        assert_eq!(
            sources_of(&installs),
            [AcfSource::Native, AcfSource::Bridge]
        );
    }
    let (replay, _, _) = installs_world(
        "darwin",
        true,
        Record::None,
        |home| {
            let native = game_folder(home, 0).to_string_lossy().into_owned();
            Ok(json!([
                { "source": "cloud", "installPath": native },
                { "source": "native" },
                { "source": "native", "installPath": "" },
                { "installPath": native },
                // Not `<steamapps>/common/<one folder>`: it cannot be removed, so it is not listed.
                { "source": "bottle", "installPath": format!("{native}/Nested") },
                copy_of("bridge", &game_folder(home, 2)),
            ]))
        },
        |_| Vec::new(),
    );
    let installs = listed(&replay).expect("a readable list");
    assert_eq!(sources_of(&installs), [AcfSource::Bridge]);
}

#[test]
fn off_macos_there_are_no_installs_and_nothing_is_read() {
    for platform in ["win32", "linux"] {
        let (replay, probe, poll) = installs_world(
            platform,
            true,
            Record::None,
            |home| Ok(three_copies(home)),
            |_| Vec::new(),
        );
        assert_eq!(listed(&replay), Some(Vec::new()), "{platform}");
        assert!(locked(&poll.calls).is_empty(), "{platform}");
        assert!(locked(&probe.argv).is_empty(), "{platform}");
    }
}

/// Rows 1 to 8 of the decision table.
#[test]
fn the_uninstall_mode_on_windows_and_linux_is_the_decision_table() {
    use Record::{Adopted, NeverAdopted, None, Unreadable};
    use Steam::{Closed, NotRun, Running, TimedOut};
    let rows: &[(&str, bool, Steam, Record, bool, &str)] = &[
        ("1", true, Running, None, false, "delegate"),
        ("1", true, TimedOut, None, false, "delegate"),
        ("1", true, NotRun, None, false, "delegate"),
        ("2", true, Running, NeverAdopted, true, "gamelib"),
        ("2", true, TimedOut, NeverAdopted, true, "gamelib"),
        ("2b", true, Running, Adopted, true, "delegate"),
        ("2b", true, TimedOut, Unreadable, true, "delegate"),
        ("3", true, Closed, None, true, "gamelib"),
        ("3", true, Closed, NeverAdopted, true, "gamelib"),
        ("4", false, Running, None, false, "delegate"),
        ("4", false, Closed, None, false, "delegate"),
        ("5", false, Running, NeverAdopted, true, "gamelib"),
        ("6", false, Closed, NeverAdopted, true, "delegate"),
        ("7", true, Closed, None, false, "delegate"),
        ("8", true, Running, None, true, "delegate"),
        ("off, confirmed", false, Running, None, true, "delegate"),
    ];
    for platform in ["win32", "linux"] {
        for &(row, setting, steam, record, confirmed, mode) in rows {
            let (replay, _) = rule_world(platform, setting, steam, record);
            assert_eq!(
                removal_mode(&replay, confirmed),
                mode,
                "row {row} on {platform}: {setting} {steam:?} {record:?} {confirmed}"
            );
        }
    }
}

/// Row 9: without the confirmation GameLib deletes nothing, and starts no process to find that out.
#[test]
fn an_unconfirmed_uninstall_on_windows_and_linux_always_goes_to_steam() {
    for platform in ["win32", "linux"] {
        for setting in [true, false] {
            for steam in STEAM_STATES {
                for record in [Record::None, Record::NeverAdopted] {
                    let at = format!("{platform} {setting} {steam:?} {record:?}");
                    let (replay, probe) = rule_world(platform, setting, steam, record);
                    assert_eq!(removal_mode(&replay, false), "delegate", "{at}");
                    if record == Record::None {
                        assert!(
                            locked(&probe.argv).is_empty(),
                            "{at}: {:?}",
                            locked(&probe.argv)
                        );
                    }
                }
            }
        }
    }
}

/// Rows 10, 11 and 12: macOS ignores the confirmation.
#[test]
fn the_uninstall_mode_on_macos_ignores_the_confirmation() {
    use Record::{Adopted, NeverAdopted, None};
    for (row, setting, record, mode) in [
        ("10", true, None, "gamelib"),
        ("10", true, NeverAdopted, "gamelib"),
        ("11", false, NeverAdopted, "direct"),
        ("12", false, None, "delegate"),
        ("12", false, Adopted, "delegate"),
    ] {
        for confirmed in [true, false] {
            let (replay, _) = rule_world("darwin", setting, Steam::Running, record);
            assert_eq!(
                removal_mode(&replay, confirmed),
                mode,
                "row {row}: {setting} {record:?} {confirmed}"
            );
        }
    }
}

/// The renderer's flow: ask the rule, confirm exactly where the query's answer shows GameLib's box,
/// then uninstall. The mode is the one that rule gives.
#[test]
fn the_route_query_and_the_uninstall_agree() {
    for platform in ["win32", "linux", "darwin"] {
        for setting in [true, false] {
            for steam in STEAM_STATES {
                for record in [Record::None, Record::NeverAdopted] {
                    let (replay, _) = rule_world(platform, setting, steam, record);
                    let rule = uninstall_route::native_rule(
                        &replay.ctx,
                        &replay.host.adoption,
                        ADOPTION_APP,
                        route::native_delete_enabled(&replay.ctx),
                    );
                    // `delegated` is the one answer with no box, so no confirmation.
                    let confirmed = rule != NativeRule::Steam;
                    let mode = match rule {
                        NativeRule::GameLib => "gamelib",
                        NativeRule::Steam => "delegate",
                        NativeRule::UnadoptedOrSteam if steam == Steam::Closed => "delegate",
                        NativeRule::UnadoptedOrSteam if platform == "darwin" => "direct",
                        NativeRule::UnadoptedOrSteam => "gamelib",
                    };
                    assert_eq!(
                        removal_mode(&replay, confirmed),
                        mode,
                        "{platform} {setting} {steam:?} {record:?}: {rule:?}"
                    );
                }
            }
        }
    }
}

// ---------------------------------------------------------------------------------------------
// `uninstall_native_copy`: the native leg of a several-installs removal (quick 261230-l5r)
// ---------------------------------------------------------------------------------------------

/// The arguments of the one removal the native leg sends.
fn native_copy_removal(replay: &AdoptionReplay) -> (Value, uninstall_route::NativeCopyEnd) {
    let facts = removal_facts(&replay.ctx, &replay.host, ADOPTION_APP);
    let seen = "/seen/steamapps/common/Game";
    let end = uninstall_route::uninstall_native_copy(
        &replay.ctx,
        &replay.host,
        ADOPTION_APP,
        &facts,
        seen,
    );
    let mut removals = replay.terminals.take_removals();
    assert_eq!(removals.len(), 1, "one removal is sent: {removals:?}");
    let sent = removals.remove(0);
    let mut expected = facts.to_inputs();
    expected.insert("appId".to_string(), json!(ADOPTION_APP));
    expected.insert("mode".to_string(), sent["mode"].clone());
    expected.insert("nativeCopy".to_string(), json!(true));
    expected.insert("expectedPath".to_string(), json!(seen));
    assert_eq!(sent, Value::Object(expected), "the facts, unchanged");
    (sent, end)
}

#[test]
fn the_native_copy_removal_goes_by_the_one_rule_and_marks_its_path_source() {
    for (setting, record, mode) in [
        (true, Record::None, "gamelib"),
        (false, Record::None, "delegate"),
        (false, Record::NeverAdopted, "direct"),
    ] {
        let at = format!("setting {setting} {record:?}");
        let (replay, _probe) = rule_world("darwin", setting, Steam::Running, record);
        let (sent, _end) = native_copy_removal(&replay);
        assert_eq!(sent["mode"], json!(mode), "{at}");
    }
}

#[test]
fn the_native_copy_removal_reaches_the_native_terminal_of_a_bridge_title() {
    use gamelib_steaminstall::bridge_facts::{bottle_dir, bottle_steamapps_dir};

    let (replay, _probe) = rule_world("darwin", true, Steam::Running, Record::None);
    let bottle = format!("GameLibSteamBridge-{ADOPTION_APP}");
    let home = replay.ctx.paths.home.clone();
    let steamapps = bottle_steamapps_dir(&home, &bottle);
    std::fs::create_dir_all(&steamapps).expect("the bridge library");
    std::fs::write(bottle_dir(&home, &bottle).join("cxbottle.conf"), "").expect("a bottle");
    std::fs::write(
        steamapps.join(format!("appmanifest_{ADOPTION_APP}.acf")),
        "",
    )
    .expect("a bridge manifest");

    // With a bridge install the ordinary route answers Bridge and sends no native removal.
    let facts = removal_facts(&replay.ctx, &replay.host, ADOPTION_APP);
    let ordinary =
        uninstall_route::uninstall(&replay.ctx, &replay.host, ADOPTION_APP, &facts, true);
    assert!(
        matches!(ordinary, UninstallAnswer::Bridge { .. }),
        "{ordinary:?}"
    );
    assert!(replay.terminals.take_removals().is_empty());

    let (sent, _end) = native_copy_removal(&replay);
    assert_eq!(sent["mode"], json!("gamelib"));
}

#[test]
fn the_ordinary_uninstall_never_carries_native_copy() {
    let (replay, _probe) = rule_world("darwin", true, Steam::Running, Record::None);
    // `removal_mode` asserts the arguments are exactly the facts, the app id and the mode.
    assert_eq!(removal_mode(&replay, true), "gamelib");
}
