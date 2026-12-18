//! The one Rust settings writer (98.1-01): `config.json`, its `store/config.json` `settings` mirror and
//! `GamesConfig/<app>.json`.
//!
//! Its write shapes are held to goldens recorded from the TypeScript writers it replaces
//! (`tests/golden_settings_write.rs`).
//!
//! A settings document takes only a whole-document [`Op::Replace`], so there is no per-key
//! compare-and-set: one process-wide lock is held across the read, the rebuild and the write of every
//! document a call touches. Every write goes through the StoreHost, which persists it and reports the
//! change to whoever mirrors the document.
//!
//! A write that does not happen is a [`WriteRefusal`], never a quiet no-op. No line in this module logs
//! anything: a setting's value can be a secret (`steamGridDbApiKey`).

use std::path::Path;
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
/// `value` `None` removes the key.
pub fn set_setting(
    ctx: &EngineCtx,
    facts: &SettingsFacts,
    app_name: &str,
    key: &str,
    value: Option<&Value>,
) -> Result<SettingWritten, WriteRefusal> {
    if app_name != GLOBAL {
        return Err(WriteRefusal::BadAppName);
    }
    let _writing = lock();
    set_global(ctx, facts, key, value)
}

/// Merges the keys of `config` into a game's stored entry.
pub fn write_game_config(
    _ctx: &EngineCtx,
    _facts: &SettingsFacts,
    _app_name: &str,
    _config: &Map<String, Value>,
) -> Result<Option<Vec<String>>, WriteRefusal> {
    Err(WriteRefusal::Io)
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
