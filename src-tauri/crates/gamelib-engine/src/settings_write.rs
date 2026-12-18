//! The one Rust settings writer (98.1-01): `config.json`, its `store/config.json` `settings` mirror and
//! `GamesConfig/<app>.json`.
//!
//! Its write shapes are held to goldens recorded from the TypeScript writers it replaces
//! (`tests/golden_settings_write.rs`).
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
//! A write that does not happen is a [`WriteRefusal`], never a quiet no-op. No line in this module logs
//! anything: a setting's value can be a secret (`steamGridDbApiKey`).

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard};

use gamelib_store::host::{Origin, Store};
use gamelib_store::json::{Json, Obj};
use gamelib_store::ops::Op;
use gamelib_store::table::row_for_key;
use serde_json::{Map, Value};

use crate::config::{global_settings_merged, SettingsFacts};
use crate::ctx::EngineCtx;

/// The `version` a settings document carries (`currentGlobalConfigVersion` and
/// `currentGameConfigVersion`).
const DOC_VERSION: &str = "v2";

/// The app name that means the global document.
const GLOBAL: &str = "default";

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

/// Sets one setting of the global document (`app_name` `default`) or of a game's.
///
/// A game's document becomes its stored entry with the key set (D-981-01); a game with no document gets
/// one holding only that key. `value` `None` removes the key.
pub fn set_setting(
    ctx: &EngineCtx,
    facts: &SettingsFacts,
    app_name: &str,
    key: &str,
    value: Option<&Value>,
) -> Result<SettingWritten, WriteRefusal> {
    let _writing = lock();
    if app_name == GLOBAL {
        set_global(ctx, facts, key, value)
    } else {
        set_game(ctx, app_name, key, value)
    }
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
    if app_name == GLOBAL {
        return Err(WriteRefusal::BadAppName);
    }
    if config.is_empty() {
        return Ok(None);
    }
    let _writing = lock();
    let game = GameDocument::open(ctx, app_name)?;
    let mut entry = game.entry();
    for (key, value) in config {
        entry.insert_js(key.clone(), Json::from(value.clone()));
    }
    game.replace(entry)?;
    Ok(Some(config.keys().cloned().collect()))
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
    let row = row_for_key("store/config").ok_or(WriteRefusal::Io)?;
    let path = ctx.paths.user_data.join("store").join("config.json");
    evict_removed(ctx, &path);
    let mirror = ctx.host.open_row(row, path).map_err(|_| WriteRefusal::Io)?;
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
    use std::sync::Arc;

    use gamelib_core::clock::SystemClock;
    use gamelib_core::shutdown::Shutdown;
    use gamelib_store::host::StoreHost;
    use gamelib_testutil::FakeHome;
    use serde_json::{json, Map, Value};

    use super::{set_setting, write_game_config, WriteRefusal};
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
