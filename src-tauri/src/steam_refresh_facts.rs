//! The facts one Steam Refresh needs, derived in Rust (98.2-14, SC2): the folders it scans and the apps it must not flip.
//!
//! The roots were the TypeScript shim's `buildRefreshRoots` (`session/refreshShim.ts`), and the goldens recorded from it
//! hold this port: the native Steam root; on macOS the Steam bottle's `steamapps` when that bottle is provisioned, every
//! ready per-game bridge bottle with its `steamapps`, and for each app a bridge bottle can hold the `steamapps` of the
//! bottle it is attributed to. The path rules are `gamelib_steaminstall::bridge_facts`'s; nothing here writes or spawns.
//!
//! The apps in flight were the keys of the TypeScript `nativeInstallsInFlight`. They are now the union of the three Rust
//! tables that see that work: the download queue, the native install table and the bridge ops' per-app flight table.
//!
//! Exit contract: no timer, no task, nothing at boot beyond storing the profile paths. Logging: nothing.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};

use gamelib_downloads::element;
use gamelib_steambridge::bottled::facts::is_provisioned;
use gamelib_steaminstall::bridge_facts::{
    bottle_dir, bottle_steamapps_dir, bridge_bottle_name_for, is_bridge_bottle_ready,
    sanitize_bottle_name, DEFAULT_BRIDGE_BOTTLE_NAME,
};
use gamelib_steamlaunch::direct::DEFAULT_STEAM_BOTTLE;
use gamelib_steamsvc::refresh_inputs::{BridgeBottle, RefreshRoots};
use gamelib_store::json::Json;
use serde_json::Value;

/// The Steam store document holding the bottle names.
const STEAM_CONFIG_ROW: &str = "steam_store/config";

/// Why the facts cannot be read: the profile is not installed yet.
const NOT_READY: &str = "steamsvc:not-ready";

/// The longest appId the Refresh takes: ten digits (a u32).
const APP_ID_MAX_DIGITS: usize = 10;

/// The most apps one Refresh takes as in flight.
const IN_FLIGHT_MAX: usize = 20_000;

/// The queue's runner word for a Steam element.
const STEAM_RUNNER: &str = "steam";

/// What the roots are built from.
pub(crate) trait RefreshFacts {
    fn is_mac(&self) -> bool;
    /// The native Steam root (`defaultSteamPath`), its `'` characters dropped.
    fn steam_root(&self) -> String;
    /// The Steam bottle's `steamapps`, `None` when that bottle is not provisioned.
    fn bottle_steamapps_root(&self) -> Option<String>;
    /// Every ready per-game bridge bottle, by ascending appId.
    fn ready_bridge_bottles(&self) -> Vec<BridgeBottle>;
    /// The `steamapps` of the bridge bottle `app_id` is attributed to, `None` when it names none.
    fn bridge_root(&self, app_id: &str) -> Option<String>;
    /// The appIds of the Steam library.
    fn library_ids(&self) -> Vec<String>;
}

fn path_text(path: &Path) -> String {
    path.to_string_lossy().into_owned()
}

/// A Steam app id the Refresh accepts: digits, at most ten.
fn is_app_id(id: &str) -> bool {
    (1..=APP_ID_MAX_DIGITS).contains(&id.len()) && id.bytes().all(|b| b.is_ascii_digit())
}

/// `^appmanifest_(\d+)\.acf$`.
fn manifest_app_id(name: &str) -> Option<&str> {
    name.strip_prefix("appmanifest_")?.strip_suffix(".acf")
}

/// `^GameLibSteamBridge-(\d+)$`.
fn per_game_suffix(name: &str) -> Option<&str> {
    name.strip_prefix(&format!("{DEFAULT_BRIDGE_BOTTLE_NAME}-"))
        .filter(|id| !id.is_empty() && id.bytes().all(|b| b.is_ascii_digit()))
}

/// Every app a ready bridge bottle can hold, not only the ids the library has: the library's, the numeric suffix of each
/// per-game bottle and the appId of every manifest found in a ready bottle. A Refresh can insert an app the library does
/// not hold yet, and a bridge manifest counts for an app only when this map names that bottle for it.
fn bridge_candidate_ids(library_ids: Vec<String>, bottles: &[BridgeBottle]) -> BTreeSet<String> {
    let mut ids: BTreeSet<String> = library_ids.into_iter().filter(|id| is_app_id(id)).collect();
    for bottle in bottles {
        if let Some(id) = per_game_suffix(&bottle.name).filter(|id| is_app_id(id)) {
            ids.insert(id.to_string());
        }
        // A bottle with no steamapps yet holds no manifest.
        let Ok(entries) = std::fs::read_dir(&bottle.steamapps_dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let name = entry.file_name();
            if let Some(id) = name
                .to_str()
                .and_then(manifest_app_id)
                .filter(|id| is_app_id(id))
            {
                ids.insert(id.to_string());
            }
        }
    }
    ids
}

/// The roots one Refresh scans. The bridge members are absent off macOS and when no bridge bottle is ready.
pub(crate) fn refresh_roots(facts: &dyn RefreshFacts) -> RefreshRoots {
    let is_mac = facts.is_mac();
    let bridge_bottles = if is_mac {
        facts.ready_bridge_bottles()
    } else {
        Vec::new()
    };
    let bridge_root_by_app = (!bridge_bottles.is_empty()).then(|| {
        bridge_candidate_ids(facts.library_ids(), &bridge_bottles)
            .into_iter()
            .map(|id| {
                let root = facts.bridge_root(&id);
                (id, root)
            })
            .collect::<BTreeMap<_, _>>()
    });
    RefreshRoots {
        steam_root: facts.steam_root(),
        bottle_steamapps_root: is_mac.then(|| facts.bottle_steamapps_root()).flatten(),
        bridge_bottles,
        bridge_root_by_app,
    }
}

/// [`RefreshFacts`] over a profile on disk: every read is made when asked, so a setting or a bottle changed a moment ago
/// is the one used.
pub(crate) struct ProfileFacts {
    pub(crate) user_data: PathBuf,
    pub(crate) home: PathBuf,
    pub(crate) is_mac: bool,
}

impl ProfileFacts {
    /// One string member of the `steam_store/config` document.
    fn bottle_config(&self, key: &str) -> Option<String> {
        crate::steaminstall_dispatch::open_steam_store(&self.user_data, STEAM_CONFIG_ROW)?
            .get(key)?
            .as_str()
            .map(str::to_string)
    }
}

impl RefreshFacts for ProfileFacts {
    fn is_mac(&self) -> bool {
        self.is_mac
    }

    fn steam_root(&self) -> String {
        let stored = std::fs::read(self.user_data.join("config.json"))
            .ok()
            .and_then(|bytes| serde_json::from_slice::<Value>(&bytes).ok())
            .and_then(|config| {
                config["defaultSettings"]["defaultSteamPath"]
                    .as_str()
                    .filter(|path| !path.is_empty())
                    .map(str::to_string)
            });
        stored
            .unwrap_or_else(|| gamelib_steamfiles::discover::discover_default().path)
            .replace('\'', "")
    }

    /// Provisioned is asked of `bottleName`, the root is `wineCrossoverBottle`'s: the two members the TypeScript read.
    fn bottle_steamapps_root(&self) -> Option<String> {
        let provisioned = self
            .bottle_config("bottleName")
            .unwrap_or_else(|| DEFAULT_STEAM_BOTTLE.to_string());
        if !is_provisioned(&self.home, &provisioned) {
            return None;
        }
        let name = self
            .bottle_config("wineCrossoverBottle")
            .filter(|name| sanitize_bottle_name(name) == Some(name.as_str()))
            .unwrap_or_else(|| DEFAULT_STEAM_BOTTLE.to_string());
        Some(path_text(&bottle_steamapps_dir(&self.home, &name)))
    }

    fn ready_bridge_bottles(&self) -> Vec<BridgeBottle> {
        // The Bottles directory itself: an empty name names no bottle.
        let Ok(entries) = std::fs::read_dir(bottle_dir(&self.home, "")) else {
            return Vec::new();
        };
        let mut names: Vec<String> = entries
            .flatten()
            .filter_map(|entry| entry.file_name().into_string().ok())
            .filter(|name| {
                per_game_suffix(name).is_some() && is_bridge_bottle_ready(&self.home, name)
            })
            .collect();
        // By name first, so two names of one number keep one order; then by the number, as JavaScript read it.
        names.sort();
        let number = |name: &str| {
            per_game_suffix(name)
                .and_then(|id| id.parse::<f64>().ok())
                .unwrap_or_default()
        };
        names.sort_by(|a, b| number(a).total_cmp(&number(b)));
        names
            .into_iter()
            .map(|name| BridgeBottle {
                steamapps_dir: path_text(&bottle_steamapps_dir(&self.home, &name)),
                name,
            })
            .collect()
    }

    fn bridge_root(&self, app_id: &str) -> Option<String> {
        bridge_bottle_name_for(app_id)
            .map(|name| path_text(&bottle_steamapps_dir(&self.home, &name)))
    }

    fn library_ids(&self) -> Vec<String> {
        gamelib_steamlib::dispatch::facade::current().map_or_else(Vec::new, |owner| {
            app_names(&gamelib_steamsvc::ports::OwnerPort::games(&owner))
        })
    }
}

/// The `app_name` of every library entry that has one.
fn app_names(games: &[Json]) -> Vec<String> {
    games
        .iter()
        .filter_map(|game| game.get("app_name")?.as_str().map(str::to_string))
        .collect()
}

/// The installed profile. The process has one; a test swaps its own in under the services slot's turn.
static PROFILE: Mutex<Option<Arc<ProfileFacts>>> = Mutex::new(None);

/// Boot: the profile the facts are read from. Stores two paths and reads nothing.
pub(crate) fn install_profile(profile: ProfileFacts) {
    *PROFILE.lock().unwrap_or_else(PoisonError::into_inner) = Some(Arc::new(profile));
}

fn profile() -> Result<Arc<ProfileFacts>, String> {
    PROFILE
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .clone()
        .ok_or_else(|| NOT_READY.to_string())
}

/// The roots one Refresh scans, read now. Reads the disk: call it off the async workers.
pub(crate) fn refresh_roots_now() -> Result<RefreshRoots, String> {
    Ok(refresh_roots(&*profile()?))
}

/// The apps of the Steam downloads in the queue, the running one and every waiting or paused one.
fn queued_steam_apps(elements: &[Json]) -> Vec<String> {
    elements
        .iter()
        .filter(|element| element::runner(element) == Some(STEAM_RUNNER))
        .filter_map(|element| element::app_name(element).map(str::to_string))
        .collect()
}

/// The union of the three sources, each app once: app ids only, at most [`IN_FLIGHT_MAX`].
fn in_flight(queue: &[Json], installs: Vec<String>, bridge_ops: Vec<String>) -> Vec<String> {
    queued_steam_apps(queue)
        .into_iter()
        .chain(installs)
        .chain(bridge_ops)
        .filter(|id| is_app_id(id))
        .collect::<BTreeSet<_>>()
        .into_iter()
        .take(IN_FLIGHT_MAX)
        .collect()
}

/// The apps a Refresh must not flip, read now. Before the download manager is booted its queue holds nothing.
pub(crate) fn in_flight_now() -> Vec<String> {
    let queue = crate::downloads_dispatch::handle().map(|handle| handle.snapshot().elements);
    let mut bridge_ops = gamelib_steambridge::flight::apps_in_flight();
    // The orchestrator's runs too (98.3): a run is in flight from before its first op until after its last.
    bridge_ops.extend(gamelib_steambridge::orchestrate::cancel::apps_in_flight());
    in_flight(
        &queue.unwrap_or_default(),
        gamelib_steaminstall::install::apps_in_flight(),
        bridge_ops,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use gamelib_testutil::FakeHome;
    use serde_json::json;

    /// The count the recorder was at when it went: a golden lost is a failure.
    const GOLDEN_CASES: usize = 7;
    const HOME_TOKEN: &str = "<HOME>";

    /// Every golden as `(id, json)`.
    fn goldens() -> Vec<(String, Value)> {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("crates/gamelib-app/tests/fixtures/golden/refresh_roots");
        let mut cases: Vec<(String, Value)> = std::fs::read_dir(dir)
            .expect("the golden folder")
            .map(|entry| entry.expect("an entry").path())
            .filter(|path| path.file_stem().is_some_and(|stem| stem != "MANIFEST"))
            .map(|path| {
                let id = path.file_stem().unwrap().to_string_lossy().into_owned();
                let text = std::fs::read_to_string(&path).expect("read the golden");
                (id, serde_json::from_str(&text).expect("golden JSON"))
            })
            .collect();
        cases.sort_by(|a, b| a.0.cmp(&b.0));
        cases
    }

    fn strings(value: &Value) -> Vec<String> {
        value
            .as_array()
            .expect("an array")
            .iter()
            .map(|v| v.as_str().expect("a string").to_string())
            .collect()
    }

    /// The production facts, with the library and the unresolvable ids the golden scripts.
    struct Replayed {
        profile: ProfileFacts,
        library: Vec<String>,
        unresolvable: Vec<String>,
    }

    impl RefreshFacts for Replayed {
        fn is_mac(&self) -> bool {
            self.profile.is_mac()
        }
        fn steam_root(&self) -> String {
            self.profile.steam_root()
        }
        fn bottle_steamapps_root(&self) -> Option<String> {
            self.profile.bottle_steamapps_root()
        }
        fn ready_bridge_bottles(&self) -> Vec<BridgeBottle> {
            self.profile.ready_bridge_bottles()
        }
        fn bridge_root(&self, app_id: &str) -> Option<String> {
            if self.unresolvable.iter().any(|id| id == app_id) {
                return None;
            }
            self.profile.bridge_root(app_id)
        }
        fn library_ids(&self) -> Vec<String> {
            self.library.clone()
        }
    }

    /// Builds a golden's tree and profile under a temp directory, and the facts over them.
    fn replayed(case: &Value, root: &Path) -> (Replayed, String) {
        let home = root.join("home");
        let user_data = root.join("userData");
        for dir in strings(&case["tree"]["dirs"]) {
            std::fs::create_dir_all(home.join(dir)).expect("tree dir");
        }
        std::fs::create_dir_all(&home).expect("home");
        for file in strings(&case["tree"]["files"]) {
            let path = home.join(file);
            std::fs::create_dir_all(path.parent().expect("a parent")).expect("tree parent");
            std::fs::write(path, "").expect("tree file");
        }
        let home_text = path_text(&home);
        let steam_path = case["defaultSteamPath"]
            .as_str()
            .expect("defaultSteamPath")
            .replace(HOME_TOKEN, &home_text);
        std::fs::create_dir_all(user_data.join("steam_store")).expect("userData");
        std::fs::write(
            user_data.join("config.json"),
            json!({ "defaultSettings": { "defaultSteamPath": steam_path } }).to_string(),
        )
        .expect("config.json");
        std::fs::write(
            user_data.join("steam_store/config.json"),
            case["bottleConfig"].to_string(),
        )
        .expect("steam_store/config.json");
        let facts = Replayed {
            profile: ProfileFacts {
                user_data,
                home,
                is_mac: case["platform"] == "darwin",
            },
            library: strings(&case["libraryIds"]),
            unresolvable: strings(&case["unresolvable"]),
        };
        (facts, home_text)
    }

    /// `value` with every string put through `rewrite`.
    fn rewritten(value: &Value, rewrite: &dyn Fn(&str) -> String) -> Value {
        match value {
            Value::String(text) => Value::String(rewrite(text)),
            Value::Array(items) => items.iter().map(|v| rewritten(v, rewrite)).collect(),
            Value::Object(map) => Value::Object(
                map.iter()
                    .map(|(key, v)| (key.clone(), rewritten(v, rewrite)))
                    .collect(),
            ),
            other => other.clone(),
        }
    }

    /// `roots` with this host's separator written `/`, as the goldens record the paths. A no-op on unix.
    fn slashed(roots: &RefreshRoots) -> Value {
        rewritten(&serde_json::to_value(roots).expect("roots"), &|text| {
            text.replace(std::path::MAIN_SEPARATOR, "/")
        })
    }

    #[test]
    fn steam_refresh_facts_roots_reproduce_every_recorded_case() {
        let cases = goldens();
        assert_eq!(cases.len(), GOLDEN_CASES);
        for (id, case) in cases {
            let temp = FakeHome::new("gamelib-refresh-roots-");
            let (facts, home) = replayed(&case, temp.root());
            // The home goes into each string, not into the JSON text: a Windows path's backslashes are no escape.
            let expected: RefreshRoots =
                serde_json::from_value(rewritten(&case["roots"], &|text| {
                    text.replace(HOME_TOKEN, &home)
                }))
                .expect("golden roots");
            assert_eq!(slashed(&refresh_roots(&facts)), slashed(&expected), "{id}");
        }
    }

    fn element(runner: &str, app_id: &str) -> Json {
        let text = json!({ "type": "update", "params": { "runner": runner, "appName": app_id } });
        gamelib_store::json::parse(text.to_string().as_bytes()).expect("an element")
    }

    fn ids(list: &[&str]) -> Vec<String> {
        list.iter().map(|id| id.to_string()).collect()
    }

    #[test]
    fn steam_refresh_facts_a_queued_steam_download_is_in_flight() {
        let queue = [
            element("steam", "570"),
            element("gog", "1"),
            element("steam", "620"),
        ];
        assert_eq!(in_flight(&queue, vec![], vec![]), ids(&["570", "620"]));
    }

    #[test]
    fn steam_refresh_facts_a_native_install_is_in_flight() {
        assert_eq!(in_flight(&[], ids(&["440"]), vec![]), ids(&["440"]));
    }

    #[test]
    fn steam_refresh_facts_a_bridge_op_is_in_flight() {
        assert_eq!(in_flight(&[], vec![], ids(&["730"])), ids(&["730"]));
    }

    #[test]
    fn steam_refresh_facts_an_orchestrator_run_is_in_flight_once() {
        use gamelib_steambridge::orchestrate::cancel;

        // In no queue, install flight or bridge op: a verify that is only the orchestrator's.
        let app = "987654321";
        let run = cancel::begin(app);
        let again = cancel::begin(app);
        assert_eq!(in_flight_now().iter().filter(|id| *id == app).count(), 1);
        drop((run, again));
        assert!(!in_flight_now().iter().any(|id| id == app));
    }

    #[test]
    fn steam_refresh_facts_an_app_no_source_holds_is_not_in_flight() {
        assert!(in_flight(&[element("gog", "570")], vec![], vec![]).is_empty());
    }

    #[test]
    fn steam_refresh_facts_in_flight_is_each_app_id_once_and_bounded() {
        let queue = [element("steam", "10"), element("steam", "../x")];
        assert_eq!(
            in_flight(&queue, ids(&["10", "12345678901"]), ids(&["10", "", "20"])),
            ids(&["10", "20"])
        );
        let many = (0..IN_FLIGHT_MAX + 5).map(|i| i.to_string()).collect();
        assert_eq!(in_flight(&[], many, vec![]).len(), IN_FLIGHT_MAX);
    }

    #[test]
    fn steam_refresh_facts_take_library_ids_from_the_entries_that_name_an_app() {
        let games: Vec<Json> = [
            r#"{"app_name":"570","title":"a"}"#,
            r#"{"title":"no name"}"#,
            r#"{"app_name":7}"#,
        ]
        .iter()
        .map(|text| gamelib_store::json::parse(text.as_bytes()).expect("an entry"))
        .collect();
        assert_eq!(app_names(&games), vec!["570".to_string()]);
    }
}
