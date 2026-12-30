//! The `route` golden family (90.2-03) replayed through `gamelib_steamlaunch::route` (90.2-15).
//!
//! Every case's steps run through the scripted ports (`tests/common`): each `rust` entry is answered in
//! order and any call the recording does not hold fails, `emits` and `opens` are compared, and each step's
//! `result` (`{ answer, metadata }`, the appId's `steam_metadata` entry after the op) must equal what the
//! TypeScript recorded.
//!
//! The world around the ports is the oracle's (`steamLaunchRoute.oracle.test.ts`, `routeWorld`), modelled
//! the same way:
//!
//! - the `steam_metadata` entries, seeded from `seed.metadata`, which the owner reads and the route writes
//!   (the `.bridge` record), and which the owner's `steamlib_mac_arch` `seedKnownFix` changes as
//!   `scriptMacArchOwner` does (a hint seeds `mac_arch: '32'` / `known-fix`; no hint retracts an unverified
//!   seed to `'unknown'`);
//! - a metadata fetch already in flight when the op starts (`seed.bridge.metadataFetch`): its appId is
//!   pending in the enricher before the first step, and it lands (its entry written, the appId drained) on
//!   the first 100 ms capture tick at or past `landsAtMs` after the op started (`withMetadataPoll`). The
//!   fetch is the oracle's, not the route's, so its store call and its syncing frames are not recorded;
//! - the Steam bottle facts the TS read through `steamBottle` (`bottleReady`, `crossoverInstalled`), the
//!   bottle monitor phase (`monitorPhase`), the prescreen lease (`sessionRefusal`) and the known-fix layer
//!   (the fake HOME's `localFixesPath`, `<appId>-steam.json`).
//!
//! One seed fact is not in the recording: `route--row1-known-fix-mac-arch-32-intel-not-seeded` ran with the
//! oracle's `appleSilicon: false`, which no seed member carries, so this replay runs it as `x64`.
//!
//! Cases replayed as documented deltas (quick 261206-boy, `route/deltas.json`, the table [`DELTAS`]). The
//! recordings stay as the TypeScript wrote them; `steamLaunchRoute.oracle.test.ts` was deleted in 90.2-25, so a
//! case is never re-recorded and `deltas.json` is the record of how the Rust differs. [`expected_case`] derives
//! the expected step from the recording, never by hand: in the two `route--bridge-route-u32-overflow-*` cases
//! the appId `4294967296` does not fit a u32, so the verdict refuses it before any read. The answer is the
//! recorded fail-closed answer of `route--bridge-route-read-rejects-signed` and the recorded `steamlib_mac_arch`
//! call is not owed. Everything else in the step is the recording.
//!
//! One more delta (95-07, folding in todo 2026-12-05): `route--row5-x64-scan-miss-carries-symbols`. The
//! TypeScript's `win64-no-shim` answer carried the whole stored miss list, a covered `SteamAPI_Init` among
//! it; the Rust answers only what `gamelib_steambridge::coverage::uncovered` says the x64 shim still lacks.
//! The expected answer's `missingSymbols` is the recorded list through that same function; the stored
//! `.bridge` scan (the `metadata` half of the result) is the recording, nothing rewrites it.
//!
//! 90.5-09 deltas (todos 2026-12-05 steam-route-scan-miss-notice-lists-covered-symbols and
//! steam-uninstall-missing-install-path-uses-outside-known-roots-text): the scan-miss rows 6 and 7 name only the
//! symbols the shim still lacks, as row 5 has since 95-07 (`route--row7-scan-miss-order-kept`, whose expected
//! `missingSymbols` is the recorded list through `uncovered`), and an uninstall with no recorded install_path refuses
//! with its own text (`route--uninstall-refused-no-install-path`).
//!
//! D-12 deltas (97-04): the failed-this-session row no longer answers bottled Steam. Its check moved after the
//! user-forced-bottle and known-bad CEG rows and it now answers the bridge, so the three `route--row2-*` cases each
//! differ in `answer` only: the bridge route for a plain failed title, and the answer of row 3 or row 4 (taken from
//! the recorded seed's acknowledgement, never typed) where those rows now come first.
//!
//! More D-12, D-16 and D-10(c) deltas (97-04), each derived from its recording and recorded in `deltas.json`:
//!
//! - the win64-no-shim row answers the bridge (`route--row5-win64-no-shim`, `route--row5-beats-row6-user-forced-bridge`,
//!   the 95-07 case `route--row5-x64-scan-miss-carries-symbols` on top of its own derivation, and the install case
//!   `route--install-prescreen-x64-no-shim-notice`, whose notice names the bridge, derived in `common`);
//! - a user-forced bridge carries no stale `drm-wrapped` (`route--row4-ceg-user-forced-bridge-falls-to-row6`);
//! - the eligibility answer of a forced-Windows copy nests the verdict read with that choice
//!   (`route--bottle-eligible-forced-windows`): the expected `bridgeRoute` is the recorded seed passed through
//!   `resolve_bridge_route` with the forced-Windows input, as 95-07 passes its list through `uncovered`, and the
//!   nested read makes one more `steamlib_mac_arch` call, answered as the recording's last was.

mod common;

use std::path::PathBuf;
use std::sync::mpsc;
use std::sync::{Arc, Mutex, MutexGuard};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use common::{
    build_ctx, golden_root, load_family_in, report, FakeHome, GoldenCase, GoldenStep, Scripted,
};
use gamelib_steambridge::coverage::uncovered;
use gamelib_steambridge::verdict::{parse_bridge_verdict, ScanArch};
use gamelib_steamlaunch::direct::{KnownFixDrm, SteamBottle};
use gamelib_steamlaunch::enrich::{Enricher, KnownFixMacArch, MetadataWrite};
use gamelib_steamlaunch::install_route;
use gamelib_steamlaunch::ports::{
    Clock, Frontend, LaunchCtx, LaunchOwner, LaunchStore, LaunchStoreName, StoreEnrich,
};
use gamelib_steamlaunch::route::{
    self, AuthLease, BottleMonitors, InstallRoute, LaunchRoute, LeaseRelease, RouteHost,
    SteamBottleFacts, UninstallRoute,
};
use serde_json::{json, Map, Value};

/// Cases the oracle ran as an Intel Mac (`appleSilicon: false`), not recorded in their seed.
const INTEL_CASES: [&str; 1] = ["route--row1-known-fix-mac-arch-32-intel-not-seeded"];

/// How long the pre-started fetch may take to reach its held store call.
const REST_LIMIT: Duration = Duration::from_secs(10);

/// The channel the enricher's sync indicator uses (the oracle's fetch sends none).
const SYNCING_CHANNEL: &str = "steamMetadataSyncing";

/// A case replayed against a documented difference from the recording (`route/deltas.json`). The recording
/// stays as the TypeScript wrote it; [`expected_case`] derives what the replay expects from it.
struct Delta {
    id: &'static str,
    /// The quick task whose reason in `deltas.json` names the difference.
    quick: &'static str,
}

const DELTAS: &[Delta] = &[
    Delta {
        id: "route--bridge-route-u32-overflow-unknown-app",
        quick: "261206-boy",
    },
    Delta {
        id: "route--bridge-route-u32-overflow-windows-only",
        quick: "261206-boy",
    },
    Delta {
        id: "route--row5-x64-scan-miss-carries-symbols",
        quick: "95-07",
    },
    Delta {
        id: "route--row2-failed-this-session",
        quick: "97-04",
    },
    Delta {
        id: "route--row2-beats-row3-user-forced-bottle",
        quick: "97-04",
    },
    Delta {
        id: "route--row2-beats-row4-ceg",
        quick: "97-04",
    },
    Delta {
        id: "route--row5-win64-no-shim",
        quick: "97-04",
    },
    Delta {
        id: "route--row5-beats-row6-user-forced-bridge",
        quick: "97-04",
    },
    Delta {
        id: "route--row4-ceg-user-forced-bridge-falls-to-row6",
        quick: "97-04",
    },
    Delta {
        id: "route--bottle-eligible-forced-windows",
        quick: "97-04",
    },
    Delta {
        id: common::INSTALL_PRESCREEN_X64_NOTICE,
        quick: "97-04",
    },
    Delta {
        id: "route--row7-scan-miss-order-kept",
        quick: "90.5-09",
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

/// The recorded fail-closed `bridge-route` answer the [`DELTAS`] cases expect.
const REJECTED_DONOR: &str = "route--bridge-route-read-rejects-signed";

/// The appId past u32 the [`DELTAS`] cases hold.
const OVERFLOW_APP_ID: &str = "4294967296";

/// A route answer without `autoCloud` (261231-f3g), a member newer than the recording. No recorded scenario holds the
/// flag, so it must be there and `false`.
fn without_auto_cloud(mut answer: Value) -> Value {
    let removed = answer.as_object_mut().and_then(|a| a.remove("autoCloud"));
    assert_eq!(removed, Some(json!(false)), "the answer's autoCloud");
    answer
}

fn locked<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|e| e.into_inner())
}

/// The in-flight fetch the oracle seeded.
struct InFlight {
    app_id: String,
    lands_at: u64,
    entry: Value,
}

/// The Steam world the oracle scripted, around the scripted ports.
struct World {
    scripted: Arc<Scripted>,
    metadata: Mutex<Map<String, Value>>,
    fetch: Option<InFlight>,
    /// The pre-started fetch's held store call.
    held: Mutex<Option<mpsc::Sender<Result<Value, String>>>>,
    fetch_thread: Mutex<Option<JoinHandle<()>>>,
    /// When the current op started (the landing is relative to it).
    op_start: Mutex<u64>,
    local_fixes: PathBuf,
    bottle_ready: bool,
    crossover_installed: bool,
    monitor_phase: Option<String>,
    session_refusal: Option<String>,
    /// The frames sent in the current step (the oracle's `peekEmits`).
    emits: Mutex<Vec<Value>>,
    /// The reads the world served the route in the current step, `"<method> <appId>"` (quick 261206-boy).
    reads: Mutex<Vec<String>>,
}

impl World {
    /// Records one read the world served the route.
    fn read(&self, method: &str, key: &str) {
        locked(&self.reads).push(format!("{method} {key}"));
    }

    /// The harness's own snapshot: not a read the route made.
    fn entry(&self, app_id: &str) -> Value {
        locked(&self.metadata)
            .get(app_id)
            .cloned()
            .unwrap_or(Value::Null)
    }

    /// Lands the in-flight fetch: its entry is written and its held store call answered (a failure, so
    /// the enricher writes nothing of its own and drains the appId).
    fn land(&self) {
        let Some(tx) = locked(&self.held).take() else {
            return;
        };
        if let Some(fetch) = &self.fetch {
            locked(&self.metadata).insert(fetch.app_id.clone(), fetch.entry.clone());
        }
        let _ = tx.send(Err("world:landed".to_string()));
    }

    /// Releases a fetch that never landed and joins its thread.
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
        let Ok(text) = std::fs::read_to_string(path) else {
            return Ok(None);
        };
        let parsed: Value = serde_json::from_str(&text).map_err(|e| e.to_string())?;
        Ok(parsed.get(key).cloned())
    }
}

/// [`LaunchOwner`] over the scripted owner, with the metadata served from the world and the
/// `seedKnownFix` effect applied.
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
        self.0.read("owner.entry", app_id);
        self.0.scripted.entry(app_id)
    }

    fn metadata(&self, app_id: &str) -> Option<Value> {
        self.0.read("owner.metadata", app_id);
        locked(&self.0.metadata).get(app_id).cloned()
    }

    fn bridge_failed(&self, app_id: &str) -> bool {
        self.0.read("owner.bridge_failed", app_id);
        self.0.scripted.bridge_failed(app_id)
    }

    fn running_bridged_app_id(&self) -> Result<u32, String> {
        self.0.read("owner.running_bridged_app_id", "-");
        self.0.scripted.running_bridged_app_id()
    }
}

/// [`LaunchStore`] over the scripted one, with the `.bridge` record read and written in the world.
struct WorldStore(Arc<World>);

impl LaunchStore for WorldStore {
    fn get(&self, store: LaunchStoreName, key: &str) -> Option<Value> {
        self.0.read("store.get", key);
        self.0.scripted.get(store, key)
    }

    fn set(&self, store: LaunchStoreName, key: &str, value: Value) -> Result<(), String> {
        self.0.scripted.set(store, key, value)
    }

    fn remove(&self, store: LaunchStoreName, key: &str) -> Result<bool, String> {
        self.0.scripted.remove(store, key)
    }

    fn keys(&self, store: LaunchStoreName) -> Vec<String> {
        self.0.read("store.keys", "-");
        self.0.scripted.keys(store)
    }

    fn global_settings(&self) -> Option<Value> {
        self.0.read("store.global_settings", "-");
        self.0.scripted.global_settings()
    }

    fn game_settings(&self, app_id: &str) -> Option<Value> {
        self.0.read("store.game_settings", app_id);
        self.0.scripted.game_settings(app_id)
    }

    fn bridge_record(&self, app_id: &str) -> Option<Value> {
        self.0.read("store.bridge_record", app_id);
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

/// [`StoreEnrich`]: only the oracle's in-flight fetch reaches it, and it is held until it lands.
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

/// [`Clock`] over the scripted one: the in-flight fetch lands on the first tick at or past `landsAtMs`.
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

/// [`Frontend`] over the scripted one, dropping the in-flight fetch's sync indicator.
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

/// The known-fix layer of the fake HOME.
struct LocalFixes(Arc<World>);

impl KnownFixMacArch for LocalFixes {
    fn mac_arch(&self, app_id: &str) -> Result<Option<Value>, String> {
        self.0.read("known_fix.mac_arch", app_id);
        self.0.known_fix(app_id, "macArch")
    }
}

impl KnownFixDrm for LocalFixes {
    fn drm(&self, app_id: &str) -> Result<Option<Value>, String> {
        self.0.read("known_fix.drm", app_id);
        self.0.known_fix(app_id, "drm")
    }
}

/// The oracle stores no `wineCrossoverBottle` or `wineVersion`.
struct NoStoredBottle;

impl SteamBottle for NoStoredBottle {
    fn stored_name(&self) -> Option<String> {
        None
    }
}

/// The world's Steam bottle, monitors and lease.
struct WorldBottle(Arc<World>);

impl SteamBottleFacts for WorldBottle {
    fn is_ready(&self, _ctx: &LaunchCtx) -> bool {
        self.0.read("bottle.is_ready", "-");
        self.0.bottle_ready
    }

    fn crossover_installed(&self, _ctx: &LaunchCtx) -> bool {
        self.0.read("bottle.crossover_installed", "-");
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
    fn phase(&self, app_id: &str) -> Option<String> {
        self.0.read("monitors.phase", app_id);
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

/// One case's world, ctx, host and enricher.
struct Replay {
    world: Arc<World>,
    ctx: LaunchCtx,
    host: RouteHost,
    enricher: Arc<Enricher>,
    home: FakeHome,
}

impl Replay {
    fn new(case: &GoldenCase) -> Replay {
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
            reads: Mutex::new(Vec::new()),
        });
        ctx.owner = Arc::new(WorldOwner(world.clone()));
        ctx.store = Arc::new(WorldStore(world.clone()));
        ctx.enrich = Arc::new(WorldEnrich(world.clone()));
        ctx.clock = Arc::new(WorldClock(world.clone()));
        ctx.frontend = Arc::new(WorldFrontend(world.clone()));
        if INTEL_CASES.contains(&case.case.as_str()) {
            ctx.arch = "x64";
        }
        let enricher = Arc::new(Enricher::new(
            world.clone(),
            Arc::new(LocalFixes(world.clone())),
        ));
        let bottle = Arc::new(WorldBottle(world.clone()));
        let host = RouteHost {
            known_fix_drm: Arc::new(LocalFixes(world.clone())),
            steam_bottle: Arc::new(NoStoredBottle),
            bottle: bottle.clone(),
            monitors: bottle.clone(),
            lease: bottle,
            shim64_path,
        };
        let replay = Replay {
            world,
            ctx,
            host,
            enricher,
            home,
        };
        replay.start_in_flight_fetch();
        replay
    }

    /// Starts the oracle's in-flight fetch and waits until it is held in its store call, so its appId is
    /// pending before the first op.
    fn start_in_flight_fetch(&self) {
        let Some(fetch) = &self.world.fetch else {
            return;
        };
        let enricher = self.enricher.clone();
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

    /// Runs one step's op; the answer as the TS recorded it.
    fn run(&self, op: &str, input: &Value) -> Value {
        *locked(&self.world.op_start) = self.ctx.clock.now_ms();
        locked(&self.world.emits).clear();
        locked(&self.world.reads).clear();
        let ctx = &self.ctx;
        let host = &self.host;
        let enricher = &self.enricher;
        match op {
            "bridge-route" => without_auto_cloud(
                route::bridge_route_verdict(
                    ctx,
                    host,
                    enricher,
                    &input["appId"],
                    input.get("windowsBuildChosen"),
                )
                .to_json(),
            ),
            "bottle-eligible" => {
                let mut answer =
                    route::bottle_eligibility_verdict(ctx, host, enricher, &input["appId"]);
                if answer["bridgeRoute"].is_object() {
                    answer["bridgeRoute"] = without_auto_cloud(answer["bridgeRoute"].take());
                }
                answer
            }
            "is-native" => {
                let app_id = input["appId"].as_str().unwrap_or_default();
                json!(route::is_native(
                    ctx.platform == "darwin",
                    ctx.owner.metadata(app_id).as_ref()
                ))
            }
            "clear-stale" => {
                let app_id = input["appId"].as_str().unwrap_or_default();
                let clears = u64::from(route::clear_stale_bridge_verdict(ctx, app_id));
                json!({ "scanClears": clears })
            }
            "install-route" => self.install(input),
            "uninstall-route" => self.uninstall(input),
            "launch-route" => self.launch(input),
            other => panic!("op {other} is not a route op"),
        }
    }

    fn forced_now(&self, app_id: &str) -> bool {
        route::is_forced_windows_via_bottle(
            self.ctx.platform == "darwin",
            self.ctx.owner.metadata(app_id).as_ref(),
        )
    }

    /// `markForcedWindowsViaBottle`, after a done, not-deferred forced-Windows terminal.
    fn mark_forced(&self, app_id: &str) {
        let mut metadata = locked(&self.world.metadata);
        let entry = metadata.entry(app_id.to_string()).or_insert_with(
            || json!({ "art_cover": "", "art_square": "", "extra": { "reqs": [] } }),
        );
        entry["forcedWindowsViaBottle"] = json!(true);
    }

    /// `install(game, args)` as 90.2-18 runs it around `route::install_route`: the `user-install` auth
    /// trigger, the stale-verdict clear, the resume pre-step, the capture, the route, then the frame and
    /// the stubbed terminal each route names (every terminal answers done), and the forced-Windows mark.
    fn install(&self, input: &Value) -> Value {
        let ctx = &self.ctx;
        let app_id = input["appId"].as_str().unwrap_or_default();
        let _ = ctx.auth.note("user-install");
        route::clear_stale_bridge_verdict(ctx, app_id);
        let resume_pending = ctx
            .owner
            .entry(app_id)
            .and_then(|e| e.pointer("/install/steamResumePending").cloned())
            .is_some_and(|v| v == Value::Bool(true));
        if resume_pending {
            let _ = ctx.install.resume(json!({ "appId": app_id }));
        }
        self.enricher.ensure_platforms_captured(ctx, app_id);
        let force_requested =
            input.pointer("/args/steamForceWindowsViaBottle") == Some(&Value::Bool(true));
        let answer = route::install_route(ctx, &self.host, app_id, force_requested);
        assert!(
            !answer.native_orphan,
            "no route case records a demoted native copy"
        );
        let forced = answer.verdict.is_some() && answer.force_windows_via_bottle;
        let done = json!({ "status": "done", "deferredToSetup": false });
        let deferred = json!({ "status": "done", "deferredToSetup": true });
        let error =
            |key: &str| json!({ "status": "error", "deferredToSetup": false, "error": key });
        let (terminal, own) = match answer.route {
            InstallRoute::SessionRefused { .. } => (None, error(route::ERROR_NOT_SIGNED_IN)),
            InstallRoute::CrossoverRequired => (None, error(route::ERROR_CROSSOVER_REQUIRED)),
            InstallRoute::Notice { notice } => {
                ctx.frontend.emit(route::NOTICE_CHANNEL, notice);
                (None, deferred)
            }
            InstallRoute::SetupRequired => {
                // The install op's own frame (261223-ujg): the app and the install to resume.
                ctx.frontend.emit(
                    route::SETUP_CHANNEL,
                    install_route::setup_request_frame(
                        app_id,
                        answer.force_windows_via_bottle,
                        input.get("args").unwrap_or(&Value::Null),
                    ),
                );
                (None, deferred)
            }
            InstallRoute::Bridge => {
                if forced {
                    self.mark_forced(app_id);
                }
                (Some(terminal("bridge-install", Value::Null)), done)
            }
            InstallRoute::Bottle {
                target_steamapps_dir,
            } => {
                if forced {
                    self.mark_forced(app_id);
                }
                let args = json!({
                    "os": "windows",
                    "targetSteamappsDirOverride": target_steamapps_dir.to_string_lossy(),
                    "pollerSource": "bottle",
                });
                (Some(terminal("depot", args)), done)
            }
            InstallRoute::Native { os } => {
                let args =
                    json!({ "os": os, "targetSteamappsDirOverride": null, "pollerSource": null });
                (Some(terminal("depot", args)), done)
            }
            InstallRoute::Handoff {
                experimental_install_app,
            } => {
                let path = input
                    .pointer("/args/path")
                    .cloned()
                    .unwrap_or_else(|| json!(""));
                let args = json!({
                    "appId": app_id,
                    "experimentalInstallApp": experimental_install_app,
                    "path": path,
                });
                (Some(terminal("handoff", args)), json!({ "status": "done" }))
            }
        };
        route_answer(terminal, self.emitted(), forced, own)
    }

    /// `uninstall(game, args)` around `route::uninstall_route`, with the stubbed terminals.
    fn uninstall(&self, input: &Value) -> Value {
        let ctx = &self.ctx;
        let app_id = input["appId"].as_str().unwrap_or_default();
        let (terminal, own) = match route::uninstall_route(ctx, &self.host, &self.enricher, app_id)
        {
            UninstallRoute::Bridge { .. } => (
                Some(terminal("bridge-uninstall", Value::Null)),
                json!({ "refused": false }),
            ),
            UninstallRoute::BottleSetupRequired => {
                ctx.frontend
                    .emit(route::SETUP_CHANNEL, json!({ "appName": app_id }));
                (None, json!({ "refused": true }))
            }
            UninstallRoute::Bottle => (
                Some(terminal("bottle-uninstall", Value::Null)),
                json!({ "refused": false }),
            ),
            UninstallRoute::Native { gamelib_delete } => {
                // No route case holds a pending adoption record, so the unadopted direct removal
                // never applies and an off setting delegates.
                let mode = if gamelib_delete {
                    "gamelib"
                } else {
                    "delegate"
                };
                (
                    Some(terminal("native-uninstall", json!({ "mode": mode }))),
                    json!({ "refused": false }),
                )
            }
            UninstallRoute::Refused { stderr } => {
                (None, json!({ "refused": true, "stderr": stderr }))
            }
        };
        route_answer(terminal, self.emitted(), self.forced_now(app_id), own)
    }

    /// `launch(game)` as 90.2-17 runs it around `route::launch_route`: the `user-play` auth trigger, the
    /// stale-verdict clear, the capture, the route, then the stubbed terminals (the update gate and the
    /// adoption gate answer the step's `updateGate` / `adoptionGate`, default launch / proceed).
    fn launch(&self, input: &Value) -> Value {
        let ctx = &self.ctx;
        let app_id = input["appId"].as_str().unwrap_or_default();
        let _ = ctx.auth.note("user-play");
        route::clear_stale_bridge_verdict(ctx, app_id);
        self.enricher.ensure_platforms_captured(ctx, app_id);
        let mut terminals: Vec<Value> = Vec::new();
        let launched = match route::launch_route(ctx, &self.host, app_id) {
            Ok(LaunchRoute::Native) => match steam_url(ctx.platform, app_id) {
                None => false,
                Some(url) => {
                    terminals.push(terminal("adoption-gate", Value::Null));
                    match input["adoptionGate"].as_str().unwrap_or("proceed") {
                        "launched" => true,
                        "opened-steam" | "refused" => false,
                        _ => {
                            let _ = ctx.opener.open(&url);
                            terminals.push(terminal("launch-watch", Value::Null));
                            true
                        }
                    }
                }
            },
            Ok(LaunchRoute::BottleMonitorLive { .. }) => true,
            Ok(LaunchRoute::Bridge { .. }) => {
                terminals.push(terminal("bridge-update-gate", Value::Null));
                if input["updateGate"] == json!("abort") {
                    false
                } else {
                    terminals.push(terminal("bridge-launch", Value::Null));
                    true
                }
            }
            Ok(LaunchRoute::BottleSetupRequired) => {
                ctx.frontend
                    .emit(route::SETUP_CHANNEL, json!({ "appName": app_id }));
                false
            }
            Ok(LaunchRoute::BottledSteam) => {
                terminals.push(terminal("bottled-steam-launch", Value::Null));
                true
            }
            Ok(LaunchRoute::CrossoverRequired { .. }) => false,
            Err(reason) => panic!("launch_route failed: {reason}"),
        };
        let names: Vec<Value> = terminals.iter().map(|t| t["name"].clone()).collect();
        let mut answer = route_answer(
            terminals.last().cloned(),
            self.emitted(),
            self.forced_now(app_id),
            json!({}),
        );
        answer["terminals"] = Value::Array(names);
        answer["launched"] = json!(launched);
        answer
    }

    /// The frames this step sent so far, as `{ channel, args }`.
    fn emitted(&self) -> Vec<Value> {
        locked(&self.world.emits).clone()
    }
}

/// One stubbed terminal as the oracle records it.
fn terminal(name: &str, args: Value) -> Value {
    json!({ "name": name, "args": args })
}

/// `buildSteamProtocolUrl(isWindows ? 'launch' : 'rungameid', appId)`.
fn steam_url(platform: &str, app_id: &str) -> Option<String> {
    if !route::numeric_app_id(app_id) {
        return None;
    }
    Some(if platform == "win32" {
        format!("steam://launch/{app_id}/Dialog")
    } else {
        format!("steam://rungameid/{app_id}")
    })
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

/// The recorded answer of [`REJECTED_DONOR`] step 0: the fail-closed `not-eligible` verdict, read with no
/// owner call.
fn rejected_answer() -> Value {
    let (cases, _) = load_family_in(&golden_root(), "route");
    let donor = cases
        .iter()
        .find(|c| c.case == REJECTED_DONOR)
        .unwrap_or_else(|| panic!("no case {REJECTED_DONOR}"));
    assert_eq!(donor.steps.len(), 1, "{REJECTED_DONOR}: one step");
    let step = &donor.steps[0];
    assert_eq!(step.op, "bridge-route", "{REJECTED_DONOR}: the op");
    assert!(step.rust.is_empty(), "{REJECTED_DONOR}: no owner call");
    let answer = step.result["answer"].clone();
    assert_eq!(
        answer["route"], "not-eligible",
        "{REJECTED_DONOR}: the recorded route"
    );
    answer
}

/// The one recorded step of a `route--row2-*` delta case, after asserting it is the recorded failed-this-session
/// answer the delta derives from.
fn row2_step<'a>(case: &'a mut GoldenCase, id: &str) -> &'a mut GoldenStep {
    assert_eq!(case.steps.len(), 1, "{id}: the steps this delta derives");
    let step = &mut case.steps[0];
    assert_eq!(step.op, "bridge-route", "{id}: the recorded op");
    assert_eq!(
        step.result["answer"]["reason"], "failed-this-session",
        "{id}: the recorded reason"
    );
    step
}

/// The route input of `route--bottle-eligible-forced-windows` read from its seed: the entry is eligible by the
/// forced-Windows choice, so `platforms_bottle_eligible`; the rest is what `assemble_route_input` reads, from the
/// recorded seed (the stored `.bridge` record, the known-fix layer, the failed set and the 64-bit shim file).
fn forced_windows_route_input(case: &GoldenCase) -> route::BridgeRouteInput {
    let id = &case.case;
    let app_id = case.steps[0].input["appId"]
        .as_str()
        .unwrap_or_else(|| panic!("{id}: the recorded appId"));
    let entry = &case.seed.metadata[app_id];
    assert_eq!(entry["forcedWindowsViaBottle"], true, "{id}: the seed");
    assert!(
        case.seed
            .files
            .keys()
            .all(|path| !path.ends_with("-steam.json")),
        "{id}: the seed holds a local known fix"
    );
    let failed = case.seed.bridge["failedThisSession"]
        .as_array()
        .is_some_and(|ids| ids.iter().any(|f| f == app_id));
    let shim = case.seed.config["paths"]["builtBridgeShim64Path"]
        .as_str()
        .and_then(|p| p.strip_prefix("<HOME>/"))
        .unwrap_or_else(|| panic!("{id}: the recorded shim path"));
    route::BridgeRouteInput {
        platforms_bottle_eligible: true,
        is_seed: route::allowlist_is_seed(app_id),
        known_fix_ceg: false,
        verdict: entry
            .get("bridge")
            .filter(|b| !b.is_null())
            .and_then(parse_bridge_verdict),
        failed_this_session: failed,
        win64_shim_present: case.seed.files.contains_key(shim),
    }
}

/// The case the replay expects: the case itself, except for a [`DELTAS`] case, derived from its recording
/// (see the module doc).
fn expected_case(mut case: GoldenCase) -> GoldenCase {
    if !DELTAS.iter().any(|d| d.id == case.case) {
        return case;
    }
    match case.case.as_str() {
        "route--bridge-route-u32-overflow-unknown-app"
        | "route--bridge-route-u32-overflow-windows-only" => {
            let id = case.case.clone();
            assert_eq!(case.steps.len(), 1, "{id}: the steps this delta derives");
            let step = &mut case.steps[0];
            assert_eq!(step.op, "bridge-route", "{id}: the recorded op");
            assert_eq!(
                step.input["appId"], OVERFLOW_APP_ID,
                "{id}: the recorded appId"
            );
            assert_eq!(step.rust.len(), 1, "{id}: the recorded owner calls");
            assert_eq!(
                step.rust[0].channel, "steamlib_mac_arch",
                "{id}: the recorded owner call"
            );
            assert!(
                step.emits.is_empty()
                    && step.bus.is_empty()
                    && step.opens.is_empty()
                    && step.spawns.is_empty()
                    && step.kills.is_empty(),
                "{id}: the recording sends, opens, spawns or kills nothing"
            );
            step.result["answer"] = rejected_answer();
            step.rust.clear();
        }
        "route--row5-x64-scan-miss-carries-symbols" => {
            let id = case.case.clone();
            assert_eq!(case.steps.len(), 1, "{id}: the steps this delta derives");
            let step = &mut case.steps[0];
            assert_eq!(step.op, "bridge-route", "{id}: the recorded op");
            assert_eq!(step.result["answer"]["reason"], "win64-no-shim", "{id}");
            assert_eq!(step.result["answer"]["route"], "bottle", "{id}");
            // D-12 (97-04): the row answers the bridge.
            step.result["answer"]["route"] = json!("bridge");
            let recorded: Vec<String> =
                serde_json::from_value(step.result["answer"]["missingSymbols"].clone())
                    .expect("the recorded missing symbols");
            let scan_arch = match step.result["metadata"]["bridge"]["scan"]["arch"].as_str() {
                Some("x64") => ScanArch::X64,
                other => panic!("{id}: the recorded scan arch is {other:?}"),
            };
            let still_missing = uncovered(scan_arch, &recorded);
            assert!(
                !still_missing.is_empty() && still_missing.len() < recorded.len(),
                "{id}: the recording must hold a covered and an uncovered symbol for the delta to mean anything"
            );
            step.result["answer"]["missingSymbols"] = json!(still_missing);
        }
        "route--row7-scan-miss-order-kept" => {
            let id = case.case.clone();
            assert_eq!(case.steps.len(), 1, "{id}: the steps this delta derives");
            let step = &mut case.steps[0];
            assert_eq!(step.op, "bridge-route", "{id}: the recorded op");
            assert_eq!(step.result["answer"]["reason"], "scan-miss", "{id}");
            let recorded: Vec<String> =
                serde_json::from_value(step.result["answer"]["missingSymbols"].clone())
                    .expect("the recorded missing symbols");
            let scan_arch = match step.result["metadata"]["bridge"]["scan"]["arch"].as_str() {
                Some("x86") => ScanArch::X86,
                Some("x64") => ScanArch::X64,
                other => panic!("{id}: the recorded scan arch is {other:?}"),
            };
            let still_missing = uncovered(scan_arch, &recorded);
            assert!(
                !still_missing.is_empty() && still_missing.len() < recorded.len(),
                "{id}: the recording must hold a covered and an uncovered symbol for the delta to mean anything"
            );
            // 90.5-09: only what the shim still lacks, in scan order; the stored scan stays as recorded.
            step.result["answer"]["missingSymbols"] = json!(still_missing);
        }
        "route--row2-failed-this-session" => {
            let step = row2_step(&mut case, "route--row2-failed-this-session");
            assert_eq!(step.result["answer"]["userRoute"], Value::Null);
            assert_eq!(step.result["answer"]["knownBadReason"], Value::Null);
            // D-12: the failed title retries the bridge; no other member changes.
            step.result["answer"]["route"] = json!("bridge");
        }
        "route--row2-beats-row3-user-forced-bottle" => {
            let step = row2_step(&mut case, "route--row2-beats-row3-user-forced-bottle");
            assert_eq!(step.result["answer"]["userRoute"], "bottle");
            assert_eq!(step.result["answer"]["route"], "bottle");
            // D-12: row 3 answers first, as its own reason; the route was already the bottle.
            step.result["answer"]["reason"] = json!("user-forced-bottle");
        }
        "route--row2-beats-row4-ceg" => {
            let ceg_acknowledged = {
                let id = "route--row2-beats-row4-ceg";
                let app_id = case.steps[0].input["appId"]
                    .as_str()
                    .unwrap_or_else(|| panic!("{id}: the recorded appId"))
                    .to_string();
                case.seed.metadata[app_id.as_str()]["bridge"]["noticeAcknowledgedFor"]
                    == "known-bad"
            };
            let step = row2_step(&mut case, "route--row2-beats-row4-ceg");
            assert_eq!(step.result["metadata"]["bridge"]["drm"], "ceg");
            assert_eq!(step.result["answer"]["userRoute"], Value::Null);
            assert_eq!(step.result["answer"]["route"], "bottle");
            assert_eq!(step.result["answer"]["noticeRequired"], false);
            // D-12: row 4 (CEG, the bridge not forced) answers first, with its reason and its owed notice.
            step.result["answer"]["reason"] = json!("known-bad");
            step.result["answer"]["knownBadReason"] = json!("drm-wrapped");
            step.result["answer"]["noticeRequired"] = json!(!ceg_acknowledged);
        }
        "route--row5-win64-no-shim" | "route--row5-beats-row6-user-forced-bridge" => {
            let id = case.case.clone();
            assert_eq!(case.steps.len(), 1, "{id}: the steps this delta derives");
            let step = &mut case.steps[0];
            assert_eq!(step.op, "bridge-route", "{id}: the recorded op");
            assert_eq!(step.result["answer"]["reason"], "win64-no-shim", "{id}");
            assert_eq!(step.result["answer"]["route"], "bottle", "{id}");
            assert_eq!(step.result["answer"]["knownBadReason"], Value::Null, "{id}");
            // D-12 (97-04): the row answers the bridge; no other member changes.
            step.result["answer"]["route"] = json!("bridge");
        }
        "route--row4-ceg-user-forced-bridge-falls-to-row6" => {
            let id = case.case.clone();
            assert_eq!(case.steps.len(), 1, "{id}: the steps this delta derives");
            let step = &mut case.steps[0];
            assert_eq!(step.op, "bridge-route", "{id}: the recorded op");
            assert_eq!(
                step.result["answer"]["reason"], "user-forced-bridge",
                "{id}"
            );
            assert_eq!(step.result["answer"]["userRoute"], "bridge", "{id}");
            assert_eq!(
                step.result["answer"]["knownBadReason"], "drm-wrapped",
                "{id}: the recorded stale reason"
            );
            // D-16 (97-04): a user-forced bridge carries no known-bad reason.
            step.result["answer"]["knownBadReason"] = Value::Null;
        }
        "route--bottle-eligible-forced-windows" => {
            let id = case.case.clone();
            assert_eq!(case.steps.len(), 1, "{id}: the steps this delta derives");
            let input = forced_windows_route_input(&case);
            let nested = without_auto_cloud(route::resolve_bridge_route(&input).to_json());
            let step = &mut case.steps[0];
            assert_eq!(step.op, "bottle-eligible", "{id}: the recorded op");
            assert_eq!(step.result["answer"]["eligible"], true, "{id}");
            assert_eq!(
                step.result["answer"]["bridgeRoute"]["route"], "not-eligible",
                "{id}: the recorded nested route"
            );
            assert_ne!(
                nested["route"], "not-eligible",
                "{id}: the nested verdict is eligible"
            );
            // D-10(c) (97-04): an eligible answer nests the verdict read with the forced-Windows choice.
            step.result["answer"]["bridgeRoute"] = nested;
            // The nested read captures the platforms once more (one more `seedKnownFix`), answered as the
            // recording's last call was.
            let last = step
                .rust
                .last()
                .unwrap_or_else(|| panic!("{id}: the recorded owner calls"))
                .clone();
            assert_eq!(last.channel, "steamlib_mac_arch", "{id}: the owner call");
            step.rust.push(last);
        }
        common::INSTALL_PRESCREEN_X64_NOTICE => {
            common::derive_install_prescreen_x64_notice(&mut case);
        }
        common::UNINSTALL_NO_INSTALL_PATH => {
            common::derive_uninstall_no_install_path(&mut case);
        }
        common::INSTALL_SETUP_FRAME_RESUME => {
            common::derive_install_setup_frame_resume(&mut case);
        }
        other => panic!("{other} is in DELTAS but expected_case has no derivation for it"),
    }
    case
}

/// Replays one case as recorded: every problem is one line naming the case and step, and each step's
/// reads (the world's read recorder).
fn replay_case(case: &GoldenCase) -> (Vec<String>, Vec<Vec<String>>) {
    let replay = Replay::new(case);
    let scripted = &replay.world.scripted;
    let mut problems = Vec::new();
    let mut reads = Vec::new();
    for (i, step) in case.steps.iter().enumerate() {
        let at = format!("{} step {i} ({})", case.case, step.op);
        scripted.begin(step);
        let input = replay.home.expand(&step.input);
        let answer = replay.run(&step.op, &input);
        reads.push(std::mem::take(&mut *locked(&replay.world.reads)));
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
        if let Err(lines) = scripted.finish() {
            problems.extend(lines.into_iter().map(|l| format!("{at}: {l}")));
        }
    }
    replay.world.finish();
    (problems, reads)
}

/// Replays one case against what the replay expects of it ([`expected_case`]).
fn replay(case: &GoldenCase) -> Vec<String> {
    replay_case(&expected_case(case.clone())).0
}

/// The cases whose every step is a `bridge-route` read.
fn bridge_route_cases() -> Vec<GoldenCase> {
    let (cases, _) = load_family_in(&golden_root(), "route");
    cases
        .into_iter()
        .filter(|c| c.steps.iter().all(|s| s.op == "bridge-route"))
        .collect()
}

fn load(case_id: &str) -> GoldenCase {
    let (cases, _) = load_family_in(&golden_root(), "route");
    cases
        .into_iter()
        .find(|c| c.case == case_id)
        .unwrap_or_else(|| panic!("no case {case_id}"))
}

fn one(case_id: &str) {
    let problems = replay(&load(case_id));
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}

/// An engine that must not be asked anything.
struct NoEngine;

impl gamelib_steamlaunch::ports::EngineOps for NoEngine {
    fn op(&self, op: &str, _args: Value) -> Result<Value, String> {
        panic!("the bridge-launch read asked the engine for {op}")
    }
}

/// 97.3 review WR-63: the update gate's read agrees with the launch route on "is this Play a bridge launch" and asks the
/// engine nothing. The CEG case is the one whose Play runs the CrossOver pre-flight.
#[test]
fn the_bridge_launch_read_runs_no_crossover_preflight() {
    for (id, bridge) in [
        ("route--launch-bridge-bottle", true),
        (
            "route--launch-bridge-failed-this-session-retries-bridge",
            true,
        ),
        (
            "route--launch-bridge-failed-ceg-falls-to-bottled-steam",
            false,
        ),
        ("route--launch-bottle-not-ready-setup", false),
    ] {
        let case = expected_case(load(id));
        let mut replay = Replay::new(&case);
        replay.ctx.engine = Arc::new(NoEngine);
        let step = &case.steps[0];
        replay.world.scripted.begin(step);
        let input = replay.home.expand(&step.input);
        let app_id = input["appId"].as_str().unwrap_or_default();
        route::clear_stale_bridge_verdict(&replay.ctx, app_id);
        replay
            .enricher
            .ensure_platforms_captured(&replay.ctx, app_id);
        assert_eq!(
            route::launches_on_bridge(&replay.ctx, &replay.host, app_id),
            bridge,
            "{id}"
        );
    }
}

#[test]
fn bridge_route_read_rejects_non_numeric() {
    one("route--bridge-route-read-rejects-non-numeric");
}

#[test]
fn bridge_route_covered_scan_miss_falls_to_pending_scan() {
    one("route--row7-covered-miss-falls-to-pending-scan");
}

#[test]
fn bridge_route_uncovered_scan_miss_routes_to_the_bridge_with_a_notice() {
    one("route--row7-scan-miss-order-kept");
}

/// Quick 261206-boy: an appId past u32 answers the fail-closed verdict and the route reads nothing for it,
/// no metadata, entry, `.bridge`, settings, known-fix or bottle read and no `steamlib_mac_arch` call (the
/// scripted owner fails on any call the derived step does not hold). The live control proves the read
/// recorder sees a route that does read.
#[test]
fn bridge_route_refuses_a_u32_overflow_app_id_before_any_read() {
    for delta in DELTAS.iter().filter(|d| d.quick == "261206-boy") {
        let case = expected_case(load(delta.id));
        let (problems, reads) = replay_case(&case);
        assert!(problems.is_empty(), "{}", problems.join("\n"));
        for (i, step_reads) in reads.iter().enumerate() {
            assert!(
                step_reads.is_empty(),
                "{} step {i}: the route read {step_reads:?}",
                delta.id
            );
        }
    }
    let control = "route--row7-covered-miss-falls-to-pending-scan";
    assert!(
        !DELTAS.iter().any(|d| d.id == control),
        "the control is not a delta"
    );
    let (problems, reads) = replay_case(&load(control));
    assert!(problems.is_empty(), "{}", problems.join("\n"));
    assert!(
        reads.first().is_some_and(|r| !r.is_empty()),
        "{control} step 0: the read recorder saw no read"
    );
}

/// `route/deltas.json` names exactly the cases [`DELTAS`] replays differently, each with a reason that names
/// its quick task, and every one is a recorded case.
#[test]
fn the_documented_route_deltas_are_exactly_those_this_replay_treats_differently() {
    let path = golden_root().join("route").join("deltas.json");
    let text = std::fs::read_to_string(&path).expect("route/deltas.json exists");
    let deltas: Value = serde_json::from_str(&text).expect("deltas.json is JSON");
    let deltas = deltas.as_object().expect("deltas.json is an object");
    let mut keys: Vec<&str> = deltas.keys().map(String::as_str).collect();
    keys.sort_unstable();
    let mut wanted: Vec<&str> = DELTAS.iter().map(|delta| delta.id).collect();
    wanted.sort_unstable();
    assert_eq!(keys, wanted, "deltas.json names the replay's delta cases");
    let (cases, _) = load_family_in(&golden_root(), "route");
    for delta in DELTAS {
        let why = deltas[delta.id].as_str().unwrap_or_default();
        assert!(!why.trim().is_empty(), "{}: the reason is empty", delta.id);
        assert!(
            why.contains(delta.quick),
            "{}: the reason names no quick {}",
            delta.id,
            delta.quick
        );
        assert!(
            cases.iter().any(|c| c.case == delta.id),
            "{}: no recorded route case has this id",
            delta.id
        );
    }
}

/// Every case that is only `bridge-route` reads.
#[test]
fn bridge_route_every_read_does_what_the_typescript_did() {
    let only = std::env::var("GOLDEN_CASE").ok();
    let mut problems = Vec::new();
    let mut compared = 0;
    for case in &bridge_route_cases() {
        if only.as_deref().is_some_and(|c| c != case.case) {
            continue;
        }
        problems.extend(replay(case));
        compared += 1;
    }
    assert!(problems.is_empty(), "{}", problems.join("\n"));
    assert!(compared > 0, "no bridge-route case ran");
    report("route bridge-route", compared, compared);
}

/// Every recorded case, every op.
#[test]
fn every_route_case_does_what_the_typescript_did() {
    let (cases, manifest) = load_family_in(&golden_root(), "route");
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
    report("route", compared, manifest.floor);
}
