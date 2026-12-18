//! The one Rust settings writer (98.1-01): `config.json`, its `store/config.json` `settings` mirror and
//! `GamesConfig/<app>.json`.
//!
//! Its write shapes are held to goldens recorded from the TypeScript writers it replaces
//! (`tests/golden_settings_write.rs`).
//!
//! The boot's two writes (98.1-04) are here too: the first `config.json` of a profile and the mirror resync.
//!
//! A global write stores the whole merged settings, as the TS did. A game's write stores only the keys the
//! user set (D-981-01): no inherited global value is ever copied into `GamesConfig/<app>.json`, so a later
//! global change keeps applying to the game.
//!
//! A settings document takes only a whole-document [`Op::Replace`], so there is no per-key
//! compare-and-set: one process-wide lock is held across the read, the rebuild and the write of every
//! document a call touches. Every write goes through the StoreHost, which persists it and reports the
//! change to whoever mirrors the document.
//!
//! What the renderer sends is untrusted, so every call is checked before the lock is taken: the app name is
//! one plain path segment, each key is a member of the generated settings descriptor
//! ([`schemas`], `settings_global` or `settings_game`), each value is one the member accepts, and
//! `engineOverride` is inside its closed grammar. One refused member refuses the whole call.
//!
//! A write that does not happen is a [`WriteRefusal`], never a quiet no-op. No line in this module logs
//! anything: a setting's value can be a secret (`steamGridDbApiKey`).

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard};

use gamelib_store::host::{plain_segment, Origin, Store};
use gamelib_store::json::{Json, Obj};
use gamelib_store::migrate::strip::accepts;
use gamelib_store::ops::Op;
use gamelib_store::schema::{schemas, Node};
use gamelib_store::table::row_for_key;
use serde_json::{Map, Value};

use crate::config::{
    factory_defaults, global_settings_merged, is_writable_engine_override, SettingsFacts,
};
use crate::ctx::EngineCtx;

/// The `version` a settings document carries (`currentGlobalConfigVersion` and
/// `currentGameConfigVersion`).
const DOC_VERSION: &str = "v2";

/// The app name that means the global document.
const GLOBAL: &str = "default";

/// The keys that are optional in the non-partial settings shape (`appSettingsShape`): for these, and for
/// these only, `null` or an absent value removes the key. The generated descriptor is the `.partial()`
/// shape, where every member is optional, so it cannot say which they are. A jest test
/// (`settingsBaseOptionalKeys.test.ts`) holds this list to the zod shape.
pub const BASE_OPTIONAL_KEYS: [&str; 10] = [
    "lastUsedLaunchOption",
    "maxSharpness",
    "otherOptions",
    "steamEngineOverride",
    "engineOverride",
    "steamOverlayOverride",
    "launchWithoutSteam",
    "gogSaves",
    "enableSteamNativeDelete",
    "experimentalFeatures",
];

static WRITE_LOCK: Mutex<()> = Mutex::new(());

/// What a write changed, so a caller can run its side effects.
#[derive(Debug, Clone, PartialEq)]
pub struct SettingWritten {
    pub key: String,
    pub old: Option<Value>,
    pub new: Option<Value>,
}

/// Why nothing was written.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WriteRefusal {
    BadAppName,
    UnknownKey,
    BadValue,
    BadEngineOverride,
    NotOptional,
    Io,
}

/// The first `config.json` of a profile (98.1-04): the factory defaults as one document write, the
/// TypeScript's `resetToDefaults` on a missing document. Answers whether it wrote.
///
/// Only an absent document is written: one that is there, readable or not, is left alone (T-98.1-09),
/// and one that cannot even be looked for is a refusal.
pub fn write_fresh_profile(ctx: &EngineCtx, facts: &SettingsFacts) -> Result<bool, WriteRefusal> {
    let _writing = lock();
    let path = ctx.paths.app_folder.join("config.json");
    if path.try_exists().map_err(|_| WriteRefusal::Io)? {
        return Ok(false);
    }
    let document = open_document(ctx, "settings/global", &path)?;
    let mut replacement = Obj::new();
    replacement.insert_js(
        "defaultSettings",
        Json::from(Value::Object(factory_defaults(ctx, facts))),
    );
    replacement.insert_js("version", Json::Str(DOC_VERSION.to_string()));
    replace(&document, replacement)?;
    Ok(true)
}

/// Brings the `settings` member of `store/config.json` in line with the merged global settings (98.1-04),
/// the TypeScript's `{...mirror, ...settings}`: every merged key wins, a key only the mirror holds stays.
/// Writes only when a parsed value differs, and answers whether it did.
///
/// The two keys a stored document may not answer (`winePrefix`, `defaultWinePrefixDir`) leave the mirror
/// too: the TypeScript spread them as `undefined`, which its JSON dropped.
pub fn resync_settings_mirror(
    ctx: &EngineCtx,
    facts: &SettingsFacts,
) -> Result<bool, WriteRefusal> {
    let _writing = lock();
    let merged = global_settings_merged(ctx, facts);
    let mirror = open_mirror(ctx)?;
    let (mut settings, mut changed) = match mirror.get("settings") {
        Some(Json::Obj(settings)) => (settings, false),
        _ => (Obj::new(), true),
    };
    for (key, value) in &merged {
        if settings.get(key).map(Json::to_value).as_ref() != Some(value) {
            settings.insert_js(key.clone(), Json::from(value.clone()));
            changed = true;
        }
    }
    for key in ["winePrefix", "defaultWinePrefixDir"] {
        if !merged.contains_key(key) && settings.remove(key).is_some() {
            changed = true;
        }
    }
    if changed {
        mirror
            .set("settings", Json::Obj(settings))
            .map_err(|_| WriteRefusal::Io)?;
    }
    Ok(changed)
}

/// Sets one setting of the global document (`app_name` `default`) or of a game's.
///
/// A game's document becomes its stored entry with the key set (D-981-01); a game with no document gets
/// one holding only that key. `value` `None` or `null` removes a [`BASE_OPTIONAL_KEYS`] key and is refused
/// for any other, except that a nullable setting stores a `null`.
pub fn set_setting(
    ctx: &EngineCtx,
    facts: &SettingsFacts,
    app_name: &str,
    key: &str,
    value: Option<&Value>,
) -> Result<SettingWritten, WriteRefusal> {
    let shape = if app_name == GLOBAL {
        &schemas().settings_global
    } else {
        check_game_name(app_name)?;
        &schemas().settings_game
    };
    let value = checked(shape, key, value)?;
    let _writing = lock();
    if app_name == GLOBAL {
        set_global(ctx, facts, key, value)
    } else {
        set_game(ctx, app_name, key, value)
    }
}

/// The validation half of [`set_setting`]: what it would answer for `value`, with nothing written. For a
/// caller whose several writes must all be acceptable before the first one happens.
pub fn check_setting(app_name: &str, key: &str, value: Option<&Value>) -> Result<(), WriteRefusal> {
    let shape = if app_name == GLOBAL {
        &schemas().settings_global
    } else {
        check_game_name(app_name)?;
        &schemas().settings_game
    };
    checked(shape, key, value).map(drop)
}

/// The launch's write-back of the Wine its own check chose (98.1-08): `global` is the default wine it just
/// downloaded, `game` the game's own. Both are checked before either is written, so a refusal writes
/// nothing; the global one is written first. Only `wineVersion` is written (D-981-01).
pub fn write_wine_versions(
    ctx: &EngineCtx,
    facts: &SettingsFacts,
    app_name: &str,
    global: Option<&Value>,
    game: Option<&Value>,
) -> Result<(), WriteRefusal> {
    const KEY: &str = "wineVersion";
    let writes: Vec<(&str, &Value)> = [(GLOBAL, global), (app_name, game)]
        .into_iter()
        .filter_map(|(name, value)| value.map(|value| (name, value)))
        .collect();
    for (name, value) in &writes {
        check_setting(name, KEY, Some(value))?;
        // The settings shape takes a partial object here; a launch must record a runnable Wine.
        if !["bin", "name", "type"]
            .iter()
            .all(|member| value.get(member).is_some_and(Value::is_string))
        {
            return Err(WriteRefusal::BadValue);
        }
    }
    for (name, value) in writes {
        set_setting(ctx, facts, name, KEY, Some(value))?;
    }
    Ok(())
}

/// The install dialogs' write: merges every key of `config` into the game's stored entry and answers the
/// names of the written keys. Keys set earlier stay set and no inherited value is copied (D-981-01). An
/// empty `config` writes nothing and answers `None`.
///
/// There is no global form: `default` is refused.
pub fn write_game_config(
    ctx: &EngineCtx,
    _facts: &SettingsFacts,
    app_name: &str,
    config: &Map<String, Value>,
) -> Result<Option<Vec<String>>, WriteRefusal> {
    check_game_name(app_name)?;
    if config.is_empty() {
        return Ok(None);
    }
    let shape = &schemas().settings_game;
    let changes = config
        .iter()
        .map(|(key, value)| checked(shape, key, Some(value)).map(|value| (key, value)))
        .collect::<Result<Vec<_>, _>>()?;
    let _writing = lock();
    let game = GameDocument::open(ctx, app_name)?;
    let mut entry = game.entry();
    for (key, value) in changes {
        match value {
            Some(value) => {
                entry.insert_js(key.clone(), Json::from(value.clone()));
            }
            None => {
                entry.remove(key);
            }
        }
    }
    game.replace(entry)?;
    Ok(Some(config.keys().cloned().collect()))
}

/// A game's name names its document, so it is one plain path segment (T-85-37). `version` is the
/// document's own member, which would overwrite the entry of a game by that name; `default` is the global
/// document's.
fn check_game_name(app_name: &str) -> Result<(), WriteRefusal> {
    if app_name == GLOBAL || app_name == "version" || !plain_segment(app_name) {
        return Err(WriteRefusal::BadAppName);
    }
    Ok(())
}

/// What a write does with `value` under `key` of the settings object `shape`: `Some` is stored, `None`
/// removes the key.
fn checked<'v>(
    shape: &Node,
    key: &str,
    value: Option<&'v Value>,
) -> Result<Option<&'v Value>, WriteRefusal> {
    let Node::Object { members, .. } = shape else {
        return Err(WriteRefusal::UnknownKey);
    };
    let member = members.get(key).ok_or(WriteRefusal::UnknownKey)?;
    match value {
        Some(Value::Null) if accepts(&member.node, &Json::Null) => Ok(value),
        None | Some(Value::Null) if BASE_OPTIONAL_KEYS.contains(&key) => Ok(None),
        None | Some(Value::Null) => Err(WriteRefusal::NotOptional),
        Some(given) if key == "engineOverride" && !is_writable_engine_override(given) => {
            Err(WriteRefusal::BadEngineOverride)
        }
        Some(given) if !accepts(&member.node, &Json::from(given.clone())) => {
            Err(WriteRefusal::BadValue)
        }
        Some(_) => Ok(value),
    }
}

fn lock() -> MutexGuard<'static, ()> {
    // A writer that panicked holds no half-built state: each call rebuilds from what is on disk.
    WRITE_LOCK.lock().unwrap_or_else(|e| e.into_inner())
}

/// `GlobalConfigV0.setSetting`: the whole merged settings with the key set, as the document's
/// `defaultSettings` and, key for key over what the mirror already holds, in the mirror.
fn set_global(
    ctx: &EngineCtx,
    facts: &SettingsFacts,
    key: &str,
    value: Option<&Value>,
) -> Result<SettingWritten, WriteRefusal> {
    let path = ctx.paths.app_folder.join("config.json");
    let document = open_document(ctx, "settings/global", &path)?;
    let mut settings = global_settings_merged(ctx, facts);
    let old = settings.get(key).cloned();
    match value {
        Some(value) => settings.insert(key.to_string(), value.clone()),
        None => settings.remove(key),
    };

    let stored = document.get("defaultSettings");
    let mut replacement = Obj::new();
    replacement.insert_js(
        "defaultSettings",
        Json::Obj(in_stored_order(
            stored.as_ref().and_then(Json::as_object),
            &settings,
        )),
    );
    replacement.insert_js("version", Json::Str(DOC_VERSION.to_string()));
    // The document first: a mirror that shows a value the document refused would read as saved.
    replace(&document, replacement)?;
    write_mirror(ctx, &settings, key, value)?;

    Ok(SettingWritten {
        key: key.to_string(),
        old,
        new: value.cloned(),
    })
}

fn set_game(
    ctx: &EngineCtx,
    app_name: &str,
    key: &str,
    value: Option<&Value>,
) -> Result<SettingWritten, WriteRefusal> {
    let game = GameDocument::open(ctx, app_name)?;
    let mut entry = game.entry();
    let old = entry.get(key).map(Json::to_value);
    match value {
        Some(value) => {
            entry.insert_js(key, Json::from(value.clone()));
        }
        None => {
            entry.remove(key);
        }
    }
    game.replace(entry)?;
    Ok(SettingWritten {
        key: key.to_string(),
        old,
        new: value.cloned(),
    })
}

/// One game's `GamesConfig/<app>.json`.
struct GameDocument<'a> {
    app_name: &'a str,
    path: PathBuf,
    store: Arc<Store>,
}

impl<'a> GameDocument<'a> {
    fn open(ctx: &EngineCtx, app_name: &'a str) -> Result<GameDocument<'a>, WriteRefusal> {
        let path = ctx
            .paths
            .app_folder
            .join("GamesConfig")
            .join(format!("{app_name}.json"));
        let store = open_document(ctx, &format!("GamesConfig/{app_name}"), &path)?;
        Ok(GameDocument {
            app_name,
            path,
            store,
        })
    }

    /// The game's stored entry, by `readStoredGameConfig`'s rule: an entry that is not an object reads
    /// as empty. Found by exact name: an app name may hold a `.`, which a store key path would split.
    fn entry(&self) -> Obj {
        match self
            .store
            .snapshot()
            .into_iter()
            .find(|(key, _)| key == self.app_name)
        {
            Some((_, Json::Obj(entry))) => entry,
            _ => Obj::new(),
        }
    }

    /// The document becomes exactly the game's entry and the version. Removing the last key of a game
    /// with no document creates none.
    fn replace(&self, entry: Obj) -> Result<(), WriteRefusal> {
        if entry.is_empty() && !self.path.exists() {
            return Ok(());
        }
        let mut replacement = Obj::new();
        replacement.insert_js(self.app_name, Json::Obj(entry));
        replacement.insert_js("version", Json::Str(DOC_VERSION.to_string()));
        replace(&self.store, replacement)
    }
}

/// The `settings` member of `store/config.json`: what the mirror holds with the key set, or the whole
/// merged settings when there is no mirror yet.
fn write_mirror(
    ctx: &EngineCtx,
    merged: &Map<String, Value>,
    key: &str,
    value: Option<&Value>,
) -> Result<(), WriteRefusal> {
    let mirror = open_mirror(ctx)?;
    let mut settings = match mirror.get("settings") {
        Some(Json::Obj(settings)) => settings,
        _ => in_stored_order(None, merged),
    };
    match value {
        Some(value) => {
            settings.insert_js(key, Json::from(value.clone()));
        }
        None => {
            settings.remove(key);
        }
    }
    mirror
        .set("settings", Json::Obj(settings))
        .map_err(|_| WriteRefusal::Io)
}

/// `store/config.json`, opened through the host.
fn open_mirror(ctx: &EngineCtx) -> Result<Arc<Store>, WriteRefusal> {
    let row = row_for_key("store/config").ok_or(WriteRefusal::Io)?;
    let path = ctx.paths.user_data.join("store").join("config.json");
    evict_removed(ctx, &path);
    ctx.host.open_row(row, path).map_err(|_| WriteRefusal::Io)
}

/// The settings document at `path`, opened through the host.
fn open_document(ctx: &EngineCtx, key: &str, path: &Path) -> Result<Arc<Store>, WriteRefusal> {
    evict_removed(ctx, path);
    ctx.host
        .open_doc(key, path.to_path_buf())
        .map_err(|_| WriteRefusal::Io)
}

/// The host keeps one view per path: a file that was removed behind it (an uninstall's settings
/// removal) must not be served, or written back, from that view.
fn evict_removed(ctx: &EngineCtx, path: &Path) {
    if !path.exists() {
        ctx.host.evict_path(path);
    }
}

fn replace(document: &Store, replacement: Obj) -> Result<(), WriteRefusal> {
    document
        .apply(Op::Replace(replacement), Origin::Rust)
        .map(|_| ())
        .map_err(|_| WriteRefusal::Io)
}

/// `values` as an ordered object: the keys `stored` holds stay where they were (and keep their stored
/// form when the value is unchanged), new keys follow.
fn in_stored_order(stored: Option<&Obj>, values: &Map<String, Value>) -> Obj {
    let mut out = Obj::new();
    for (key, was) in stored.into_iter().flat_map(Obj::iter) {
        if let Some(value) = values.get(key) {
            let kept = if was.to_value() == *value {
                was.clone()
            } else {
                Json::from(value.clone())
            };
            out.insert_js(key.clone(), kept);
        }
    }
    for (key, value) in values {
        if !out.contains_key(key) {
            out.insert_js(key.clone(), Json::from(value.clone()));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;
    use std::path::{Path, PathBuf};
    use std::sync::{Arc, Barrier};

    use gamelib_core::clock::SystemClock;
    use gamelib_core::shutdown::Shutdown;
    use gamelib_store::host::StoreHost;
    use gamelib_testutil::FakeHome;
    use serde_json::{json, Map, Value};

    use super::{
        resync_settings_mirror, set_setting, write_fresh_profile, write_game_config, WriteRefusal,
    };
    use crate::config::SettingsFacts;
    use crate::ctx::{EngineCtx, EnginePaths, Platform};

    const APP: &str = "app-a";

    /// A fake profile with a context over it; the settings documents live under its root.
    struct Fake {
        home: FakeHome,
        ctx: EngineCtx,
        facts: SettingsFacts,
    }

    impl Fake {
        fn new() -> Fake {
            let home = FakeHome::new("engine-settings-write-");
            let root = home.root().to_path_buf();
            let ctx = EngineCtx::new(
                Arc::new(StoreHost::new()),
                Arc::new(SystemClock),
                Platform::Mac,
                EnginePaths {
                    app_folder: root.join("app"),
                    user_data: root.join("app"),
                    tools_path: root.join("app").join("tools"),
                    user_home: root.clone(),
                    temp: root.join("tmp"),
                },
                Shutdown::new(),
            );
            Fake {
                home,
                ctx,
                facts: SettingsFacts::default(),
            }
        }

        fn set(&self, app: &str, key: &str, value: Value) -> Result<(), WriteRefusal> {
            set_setting(&self.ctx, &self.facts, app, key, Some(&value)).map(|_| ())
        }

        fn unset(&self, app: &str, key: &str) -> Result<(), WriteRefusal> {
            set_setting(&self.ctx, &self.facts, app, key, None).map(|_| ())
        }

        fn write_config(
            &self,
            app: &str,
            config: Value,
        ) -> Result<Option<Vec<String>>, WriteRefusal> {
            let config: Map<String, Value> = config.as_object().cloned().unwrap();
            write_game_config(&self.ctx, &self.facts, app, &config)
        }

        fn global_document(&self) -> Value {
            let path = self.home.root().join("app").join("config.json");
            serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap()
        }

        fn path(&self, app: &str) -> std::path::PathBuf {
            self.home
                .root()
                .join("app")
                .join("GamesConfig")
                .join(format!("{app}.json"))
        }

        /// The game's document as parsed JSON; `Null` when there is no file.
        fn document(&self, app: &str) -> Value {
            std::fs::read(self.path(app))
                .ok()
                .map(|bytes| serde_json::from_slice(&bytes).unwrap())
                .unwrap_or(Value::Null)
        }
    }

    /// The bytes of every file under the profile, by path.
    fn tree(dir: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
        let mut out = BTreeMap::new();
        for entry in std::fs::read_dir(dir).into_iter().flatten().flatten() {
            let path = entry.path();
            if path.is_dir() {
                out.extend(tree(&path));
            } else {
                out.insert(path.clone(), std::fs::read(&path).unwrap());
            }
        }
        out
    }

    /// A profile holding one global write and one game write.
    fn seeded() -> Fake {
        let fake = Fake::new();
        fake.set("default", "language", json!("fr")).unwrap();
        fake.set(APP, "showFps", json!(true)).unwrap();
        fake
    }

    #[test]
    fn an_app_name_that_is_not_one_plain_segment_is_refused() {
        let fake = seeded();
        let before = tree(fake.home.root());
        for app in ["..", "a..b", "x/y", "../config", "", "version"] {
            assert_eq!(
                fake.set(app, "language", json!("de")),
                Err(WriteRefusal::BadAppName),
                "{app:?}"
            );
            assert_eq!(
                fake.write_config(app, json!({ "language": "de" })),
                Err(WriteRefusal::BadAppName),
                "{app:?}"
            );
            assert_eq!(
                fake.write_config(app, json!({})),
                Err(WriteRefusal::BadAppName),
                "{app:?}"
            );
        }
        assert_eq!(tree(fake.home.root()), before);
    }

    #[test]
    fn a_refused_key_or_value_writes_nothing() {
        let fake = seeded();
        let before = tree(fake.home.root());
        let refused = [
            (APP, "noSuchKey", json!("x"), WriteRefusal::UnknownKey),
            ("default", "noSuchKey", json!("x"), WriteRefusal::UnknownKey),
            // A global-only key is not a game's.
            (
                APP,
                "steamGridDbApiKey",
                json!("x"),
                WriteRefusal::UnknownKey,
            ),
            (APP, "showFps", json!("yes"), WriteRefusal::BadValue),
            ("default", "maxWorkers", json!("4"), WriteRefusal::BadValue),
            (
                APP,
                "wrapperOptions",
                json!([{ "exe": "a" }]),
                WriteRefusal::BadValue,
            ),
            (
                APP,
                "engineOverride",
                json!("/bin/wine"),
                WriteRefusal::BadEngineOverride,
            ),
            (
                APP,
                "engineOverride",
                json!(7),
                WriteRefusal::BadEngineOverride,
            ),
            (APP, "showFps", Value::Null, WriteRefusal::NotOptional),
            (
                "default",
                "language",
                Value::Null,
                WriteRefusal::NotOptional,
            ),
        ];
        for (app, key, value, want) in refused {
            assert_eq!(
                fake.set(app, key, value.clone()),
                Err(want),
                "{key} {value}"
            );
        }
        assert_eq!(fake.unset(APP, "showFps"), Err(WriteRefusal::NotOptional));
        // One refused member refuses the whole payload.
        for (payload, want) in [
            (
                json!({ "language": "de", "noSuchKey": 1 }),
                WriteRefusal::UnknownKey,
            ),
            (
                json!({ "language": "de", "showFps": "yes" }),
                WriteRefusal::BadValue,
            ),
            (
                json!({ "language": "de", "engineOverride": "bogus" }),
                WriteRefusal::BadEngineOverride,
            ),
            (
                json!({ "language": "de", "showFps": null }),
                WriteRefusal::NotOptional,
            ),
        ] {
            assert_eq!(
                fake.write_config(APP, payload.clone()),
                Err(want),
                "{payload}"
            );
        }
        assert_eq!(tree(fake.home.root()), before);
    }

    #[test]
    fn null_or_absent_removes_an_optional_key() {
        let fake = seeded();
        fake.set(APP, "engineOverride", json!("crossover")).unwrap();
        fake.set(APP, "engineOverride", Value::Null).unwrap();
        let only_show_fps = json!({ APP: { "showFps": true }, "version": "v2" });
        assert_eq!(fake.document(APP), only_show_fps);
        fake.set(APP, "maxSharpness", json!(3)).unwrap();
        fake.unset(APP, "maxSharpness").unwrap();
        assert_eq!(fake.document(APP), only_show_fps);
        fake.set(APP, "otherOptions", json!("-x")).unwrap();
        let written = fake.write_config(APP, json!({ "otherOptions": null }));
        assert_eq!(written, Ok(Some(vec!["otherOptions".to_string()])));
        assert_eq!(fake.document(APP), only_show_fps);
    }

    #[test]
    fn a_nullable_setting_stores_its_null() {
        let fake = seeded();
        fake.set("default", "focusRow", Value::Null).unwrap();
        let config = fake.global_document();
        assert_eq!(config["defaultSettings"]["focusRow"], Value::Null);
        assert!(config["defaultSettings"]
            .as_object()
            .unwrap()
            .contains_key("focusRow"));
    }

    #[test]
    fn a_document_from_a_newer_version_refuses_the_write() {
        let fake = seeded();
        let newer = r#"{"app-a":{"showFps":true},"version":"v99"}"#;
        std::fs::write(fake.path("app-z"), newer).unwrap();
        assert_eq!(
            fake.set("app-z", "language", json!("de")),
            Err(WriteRefusal::Io)
        );
        assert_eq!(std::fs::read_to_string(fake.path("app-z")).unwrap(), newer);
    }

    #[test]
    fn adjacency_a_write_touches_one_key_of_one_game() {
        let fake = seeded();
        fake.set("app-b", "showFps", json!(false)).unwrap();
        fake.set("app-b", "language", json!("it")).unwrap();
        let other = std::fs::read(fake.path("app-b")).unwrap();
        let global = fake.global_document();
        fake.set(APP, "language", json!("de")).unwrap();
        assert_eq!(std::fs::read(fake.path("app-b")).unwrap(), other);
        assert_eq!(fake.global_document(), global);
        assert_eq!(
            fake.document(APP),
            json!({ APP: { "showFps": true, "language": "de" }, "version": "v2" })
        );
    }

    #[test]
    fn idempotency_a_second_identical_write_changes_no_byte() {
        let fake = seeded();
        fake.set("default", "maxWorkers", json!(2)).unwrap();
        fake.set(APP, "language", json!("de")).unwrap();
        let config = json!({ "winePrefix": "/p" });
        fake.write_config(APP, config.clone()).unwrap();
        let before = tree(fake.home.root());
        fake.set("default", "maxWorkers", json!(2)).unwrap();
        fake.set(APP, "language", json!("de")).unwrap();
        fake.write_config(APP, config).unwrap();
        assert_eq!(tree(fake.home.root()), before);
    }

    #[test]
    fn concurrency_two_writers_of_one_game_lose_no_update() {
        let fake = Fake::new();
        for round in 0..40 {
            let app = format!("game-{round}");
            let start = Barrier::new(2);
            std::thread::scope(|scope| {
                for (key, value) in [("showFps", json!(true)), ("language", json!("de"))] {
                    let (fake, app, start) = (&fake, &app, &start);
                    scope.spawn(move || {
                        start.wait();
                        fake.set(app, key, value).unwrap();
                    });
                }
            });
            assert_eq!(
                fake.document(&app),
                json!({ app.as_str(): { "showFps": true, "language": "de" }, "version": "v2" }),
                "round {round}"
            );
        }
    }

    #[test]
    fn a_game_write_copies_no_global_value() {
        let fake = Fake::new();
        fake.set("default", "enableEsync", json!(false)).unwrap();
        fake.set(APP, "showFps", json!(true)).unwrap();
        fake.set(APP, "language", json!("de")).unwrap();
        assert_eq!(
            fake.document(APP),
            json!({ APP: { "showFps": true, "language": "de" }, "version": "v2" })
        );
    }

    #[test]
    fn write_config_merges_and_an_empty_payload_writes_nothing() {
        let fake = Fake::new();
        assert_eq!(fake.write_config(APP, json!({})), Ok(None));
        assert_eq!(fake.document(APP), Value::Null);
        fake.set(APP, "showFps", json!(true)).unwrap();
        let payload = json!({ "winePrefix": "/p", "language": "fr" });
        let written = fake.write_config(APP, payload).unwrap().unwrap();
        assert_eq!(written, ["language", "winePrefix"]);
        assert_eq!(
            fake.document(APP),
            json!({
                APP: { "showFps": true, "winePrefix": "/p", "language": "fr" },
                "version": "v2"
            })
        );
        assert_eq!(
            fake.write_config("default", json!({ "language": "fr" })),
            Err(WriteRefusal::BadAppName)
        );
    }

    #[test]
    fn the_fresh_profile_write_runs_only_when_there_is_no_config() {
        let fake = Fake::new();
        assert_eq!(write_fresh_profile(&fake.ctx, &fake.facts), Ok(true));
        assert_eq!(fake.global_document()["version"], json!("v2"));
        assert_eq!(write_fresh_profile(&fake.ctx, &fake.facts), Ok(false));
        // A present document is left alone whatever it holds, a corrupt one included (T-98.1-09).
        for held in ["{}", "not json", ""] {
            let path = fake.home.root().join("app").join("config.json");
            std::fs::write(&path, held).unwrap();
            assert_eq!(
                write_fresh_profile(&fake.ctx, &fake.facts),
                Ok(false),
                "{held:?}"
            );
            assert_eq!(std::fs::read_to_string(&path).unwrap(), held);
        }
    }

    #[test]
    fn a_resync_drops_the_two_keys_a_stored_document_does_not_answer() {
        let fake = Fake::new();
        let app = fake.home.root().join("app");
        std::fs::create_dir_all(app.join("store")).unwrap();
        let document = r#"{"defaultSettings":{"language":"fr"},"version":"v2"}"#;
        std::fs::write(app.join("config.json"), document).unwrap();
        let mirror = r#"{"settings":{"winePrefix":"/old","defaultWinePrefixDir":"/old","mirrorOnly":1},"games":{}}"#;
        std::fs::write(app.join("store").join("config.json"), mirror).unwrap();
        assert_eq!(resync_settings_mirror(&fake.ctx, &fake.facts), Ok(true));
        let store: Value =
            serde_json::from_slice(&std::fs::read(app.join("store").join("config.json")).unwrap())
                .unwrap();
        let settings = store["settings"].as_object().unwrap();
        assert!(!settings.contains_key("winePrefix"));
        assert!(!settings.contains_key("defaultWinePrefixDir"));
        assert_eq!(settings["mirrorOnly"], json!(1));
        assert_eq!(settings["language"], json!("fr"));
        assert_eq!(store["games"], json!({}));
        assert_eq!(
            std::fs::read_to_string(app.join("config.json")).unwrap(),
            document
        );
        assert_eq!(resync_settings_mirror(&fake.ctx, &fake.facts), Ok(false));
    }

    #[test]
    fn removing_a_key_from_a_game_with_no_document_creates_none() {
        let fake = Fake::new();
        fake.unset(APP, "engineOverride").unwrap();
        assert_eq!(fake.document(APP), Value::Null);
    }

    #[test]
    fn a_document_removed_behind_the_host_stays_removed() {
        let fake = Fake::new();
        fake.set(APP, "showFps", json!(true)).unwrap();
        std::fs::remove_file(fake.path(APP)).unwrap();
        fake.set(APP, "language", json!("de")).unwrap();
        assert_eq!(
            fake.document(APP),
            json!({ APP: { "language": "de" }, "version": "v2" })
        );
    }
}
