//! The `launch` golden family (90.2-02) replayed through `gamelib_steamlaunch::play` (90.2-17).
//!
//! The oracle (`steamLaunchPlay.oracle.test.ts`) drove the real `dispatchSteamLaunch` with its
//! hand-offs stubbed at their entry and named in `result.terminals`: the adoption gate, the launch
//! watch, the direct-launch verdict and launch, and (on the bridge cases) the bridge update gate and
//! `launchBridgeGame`. This replay stubs the same hand-offs through [`PlayTerminals`] and records them
//! the same way, so each step's `result` (`{ answer | answers, terminals, dialogs }`) is compared whole.
//!
//! Everything else runs for real over the scripted ports (`tests/common`): every `rust` entry is
//! answered in order and any call the recording does not hold fails, and `spawns`, `opens` and `emits`
//! are compared.
//!
//! The catalog: the oracle's i18next was never initialised, so a lookup answered its key. The replay
//! loads a catalog that maps each key Play uses to its own key text, so the recorded notice body is the
//! proof that Play looked up that key.

mod common;

use std::path::Path;
use std::sync::{Arc, Mutex, MutexGuard};

use common::{build_ctx, golden_root, load_family_in, FakeHome, GoldenCase, GoldenStep, Scripted};
use gamelib_i18n::Catalog;
use gamelib_steamlaunch::adoption::PlayGate;
use gamelib_steamlaunch::direct::{
    DirectLaunchKind, DirectLaunchOutcome, DirectLaunchVerdict, KnownFixDrm, LaunchPlan, Reason,
    SteamBottle, Verdict, Warning,
};
use gamelib_steamlaunch::enrich::{Enricher, KnownFixMacArch, MetadataWrite};
use gamelib_steamlaunch::play::{self, PlayHost, PlayTerminals};
use gamelib_steamlaunch::ports::LaunchCtx;
use gamelib_steamlaunch::route::{
    AuthLease, BottleMonitors, LeaseRelease, RouteHost, SteamBottleFacts,
};
use serde_json::{json, Value};

/// Cases the oracle ran as an Intel Mac (`appleSilicon: false`), not recorded in their seed.
const INTEL_CASES: [&str; 1] = ["launch--mac-native-rungameid-intel"];

/// The catalog keys Play looks up.
const CATALOG_KEYS: [(&str, &str); 1] = [("steam.bridge.alreadyLaunching", "gamelib")];

fn locked<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|e| e.into_inner())
}

// ---------------------------------------------------------------------------------------------
// The stubbed hand-offs
// ---------------------------------------------------------------------------------------------

/// The oracle's `stubHandOffs`: each hand-off records `{ name, args: { appId } }` and answers what the
/// step's `input.handOffs` scripted.
struct Terminals {
    hand_offs: Value,
    seen: Mutex<Vec<Value>>,
}

impl Terminals {
    fn new(hand_offs: &Value) -> Arc<Terminals> {
        Arc::new(Terminals {
            hand_offs: hand_offs.clone(),
            seen: Mutex::new(Vec::new()),
        })
    }

    fn record(&self, name: &str, app_id: &str) {
        locked(&self.seen).push(json!({ "name": name, "args": { "appId": app_id } }));
    }

    fn take(&self) -> Vec<Value> {
        std::mem::take(&mut *locked(&self.seen))
    }

    fn scripted(&self, key: &str) -> Option<&Value> {
        self.hand_offs.get(key)
    }
}

impl PlayTerminals for Terminals {
    fn adoption_gate(&self, _ctx: &LaunchCtx, app_id: &str) -> Result<PlayGate, String> {
        self.record("adoption-gate", app_id);
        match self.scripted("adoption").and_then(Value::as_str) {
            None | Some("proceed") => Ok(PlayGate::Proceed),
            Some("launched") => Ok(PlayGate::Launched),
            Some("opened-steam") => Ok(PlayGate::OpenedSteam),
            Some("refused") => Ok(PlayGate::Refused),
            Some("throw") => Err("oracle: adoption gate failed".to_string()),
            Some(other) => panic!("handOffs.adoption {other} is not scripted"),
        }
    }

    fn launch_watch(&self, _ctx: &LaunchCtx, app_id: &str) {
        // The oracle's stub was handed `(deps, appId)` and recorded the appId.
        self.record("launch-watch", app_id);
    }

    fn direct_verdict(&self, _ctx: &LaunchCtx, app_id: &str) -> DirectLaunchVerdict {
        self.record("direct-verdict", app_id);
        DirectLaunchVerdict::Answered(
            if self.scripted("directApplies") == Some(&Value::Bool(false)) {
                Verdict::No(Reason::SteamDrm)
            } else {
                Verdict::Applies {
                    kind: DirectLaunchKind::MacNative,
                    warning: Warning::None,
                    launch: LaunchPlan::default(),
                }
            },
        )
    }

    fn launch_without_steam(&self, _ctx: &LaunchCtx, app_id: &str) -> DirectLaunchOutcome {
        self.record("direct-launch", app_id);
        if self.scripted("direct") == Some(&Value::Bool(false)) {
            DirectLaunchOutcome::NotStarted
        } else {
            DirectLaunchOutcome::Started
        }
    }
}

// ---------------------------------------------------------------------------------------------
// The world around the route
// ---------------------------------------------------------------------------------------------

/// No known fix (the oracle's profile carries none) and no metadata write (every case's platforms are
/// captured, so nothing is fetched).
struct NoFixes;

impl KnownFixMacArch for NoFixes {
    fn mac_arch(&self, _app_id: &str) -> Result<Option<Value>, String> {
        Ok(None)
    }
}

impl KnownFixDrm for NoFixes {
    fn drm(&self, _app_id: &str) -> Result<Option<Value>, String> {
        Ok(None)
    }
}

impl MetadataWrite for NoFixes {
    fn set_if_unchanged(
        &self,
        app_id: &str,
        _expected: Option<&Value>,
        _entry: Value,
        _now_ms: u64,
    ) -> Result<bool, String> {
        panic!("no launch case fetches metadata, but appId {app_id} was written");
    }
}

impl SteamBottle for NoFixes {
    fn stored_name(&self) -> Option<String> {
        None
    }
}

/// The oracle's `steamBottle`: ready as seeded, CrossOver installed, no stored row; no live monitor.
struct Bottle {
    ready: bool,
}

impl SteamBottleFacts for Bottle {
    fn is_ready(&self, _ctx: &LaunchCtx) -> bool {
        self.ready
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

impl BottleMonitors for Bottle {
    fn phase(&self, _app_id: &str) -> Option<String> {
        None
    }
}

impl AuthLease for Bottle {
    fn acquire(&self, _reason: &str, _app_id: &str) -> Result<LeaseRelease, String> {
        Ok(Box::new(|| {}))
    }
}

/// A catalog whose every Play key renders as itself (`<ns>:<key>`), as the oracle's i18next did.
fn key_echo_catalog(home: &FakeHome) -> Catalog {
    let locales = home.path().join("locales");
    let mut namespaces = serde_json::Map::new();
    for (key, ns) in CATALOG_KEYS {
        let doc = namespaces
            .entry(ns.to_string())
            .or_insert_with(|| json!({}));
        let mut node = doc;
        let parts: Vec<&str> = key.split('.').collect();
        for part in &parts[..parts.len() - 1] {
            node = node
                .as_object_mut()
                .expect("a namespace node")
                .entry(part.to_string())
                .or_insert_with(|| json!({}));
        }
        node[parts[parts.len() - 1]] = json!(format!("{ns}:{key}"));
    }
    let en = locales.join("en");
    std::fs::create_dir_all(&en).expect("create the catalog dir");
    for (ns, doc) in namespaces {
        std::fs::write(en.join(format!("{ns}.json")), doc.to_string()).expect("write a catalog");
    }
    Catalog::load(Path::new(&locales), "en")
}

// ---------------------------------------------------------------------------------------------
// The replay
// ---------------------------------------------------------------------------------------------

/// One case's ctx and hosts.
struct Replay {
    scripted: Arc<Scripted>,
    ctx: LaunchCtx,
    enricher: Arc<Enricher>,
    route: Arc<RouteHost>,
    home: FakeHome,
}

impl Replay {
    fn new(case: &GoldenCase) -> Replay {
        let home = FakeHome::for_case(case);
        let scripted = Scripted::new(case, &home);
        let mut ctx = build_ctx(case, &scripted, &home);
        ctx.catalog = Arc::new(key_echo_catalog(&home));
        if INTEL_CASES.contains(&case.case.as_str()) {
            ctx.arch = "x64";
        }
        let enricher = Arc::new(Enricher::new(Arc::new(NoFixes), Arc::new(NoFixes)));
        let bottle = Arc::new(Bottle {
            ready: scripted.bridge()["bottleReady"] != Value::Bool(false),
        });
        let route = Arc::new(RouteHost {
            known_fix_drm: Arc::new(NoFixes),
            steam_bottle: Arc::new(NoFixes),
            bottle: bottle.clone(),
            monitors: bottle.clone(),
            lease: bottle,
            shim64_path: ctx.paths.built_bridge_shim64.clone(),
        });
        Replay {
            scripted,
            ctx,
            enricher,
            route,
            home,
        }
    }

    fn host(&self, terminals: &Arc<Terminals>) -> PlayHost {
        PlayHost {
            enricher: self.enricher.clone(),
            route: self.route.clone(),
            terminals: terminals.clone(),
        }
    }

    /// One press, its answer as the oracle's `answerOf` recorded it.
    fn press(&self, host: &PlayHost, app_id: &str) -> Value {
        match play::play(&self.ctx, host, app_id) {
            Ok(answer) => answer.to_json(),
            Err(error) => json!({ "error": error }),
        }
    }

    /// Runs one step's op; the step's `result` as the oracle recorded it.
    fn run(&self, step: &GoldenStep) -> Value {
        let input = &step.input;
        let terminals = Terminals::new(&input["handOffs"]);
        let host = self.host(&terminals);
        let app_id = input["appId"].as_str().unwrap_or_default();
        let answers = match step.op.as_str() {
            "play" => json!({ "answer": self.press(&host, app_id) }),
            other => panic!("op {other} is not a launch op"),
        };
        let mut result = answers;
        result["terminals"] = Value::Array(terminals.take());
        // No Play path shows a message box (ruling 8: the native route asks no update prompt).
        result["dialogs"] = json!([]);
        result
    }
}

fn replay(case: &GoldenCase) -> Vec<String> {
    let world = Replay::new(case);
    let mut problems = Vec::new();
    for (index, step) in case.steps.iter().enumerate() {
        let at = format!("{} step {index} ({})", case.case, step.op);
        world.scripted.begin(step);
        let result = world.home.normalise(&world.run(step));
        if result != step.result {
            problems.push(format!(
                "{at}: result recorded {}, the Rust answered {result}",
                step.result
            ));
        }
        if let Err(lines) = world.scripted.finish() {
            problems.extend(lines.into_iter().map(|l| format!("{at}: {l}")));
        }
    }
    problems
}

fn one(case_id: &str) {
    let (cases, _) = load_family_in(&golden_root(), "launch");
    let case = cases
        .iter()
        .find(|c| c.case == case_id)
        .unwrap_or_else(|| panic!("no launch case {case_id}"));
    let problems = replay(case);
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}

/// The tracer: a macOS native Play leads the flight, notes the auth trigger, seeds the known-fix arch,
/// passes the adoption gate, opens `steam://rungameid/<id>` through a detached `open -g` helper, waits
/// the watch, writes the recent game and settles the flight with `true`.
#[test]
fn mac_native_rungameid() {
    one("launch--mac-native-rungameid");
}
