//! The `steam_metadata` writes the owner makes (D-10, D-13): two sub-keys of an entry the TS still owns.
//!
//! `store_cache/steam_metadata.json` holds one object per appId (art URLs, `extra`, the Mac arch verdict,
//! `forcedWindowsViaBottle`, ...). Its other writers are TS read-modify-writes that replace a whole entry
//! (`steamMetadataStore.set(appId, {...existing, ...})`), so the owner never does the same: a
//! whole-entry write from here would lose whatever the TS wrote between the read and the write (the
//! `mac_arch--ts-metadata-rmw-read-before-verdict-loses-verdict` golden is that loss). The owner writes one
//! sub-key at a time through a dot path (`<appId>.<key>`), which the store applies atomically and which
//! keeps the key order of the entry, and then the entry's `__timestamp.<appId>`, as `CacheStore.set` does.
//!
//! Three writes are the owner's: `art_square` (the art-URL migration at open), `forcedWindowsViaBottle`
//! (cleared by a confirmed-absent bottle or bridge uninstall) and the Mac arch keys (`mac_arch`,
//! `mac_arch_source`, `mac_arch_verified`, written by the Mac arch ops). A sub-key is never written into an
//! entry that is not there, with one exception: the Mac arch ops write the TS's fabricated base entry plus
//! their keys when the app has none ([`Owner::write_metadata_entry_or_subkeys`]), exactly as the TS did.

use std::io;
use std::path::Path;
use std::sync::Arc;

use gamelib_core::clock::Clock;
use gamelib_info::cache_view::js_date_string;
use gamelib_store::host::{Store, StoreHost};
use gamelib_store::json::{Json, Obj};

use crate::owner::Owner;

/// The store's file name under `store_cache/`: no lifespan, no invalidation (D-05 of the TS store).
pub const STEAM_METADATA: &str = "steam_metadata";

/// The old landscape capsule file name the art-URL migration looks for.
pub const OLD_ART: &str = "capsule_616x353.jpg";
/// The portrait library capsule it becomes.
pub const NEW_ART: &str = "library_600x900.jpg";

/// `art_square.replace(OLD_ART, NEW_ART)`: the first occurrence only, as JS `String.replace` with a string
/// pattern does. `None` when the URL holds no old name (so a migrated URL is left alone: the rewrite is
/// idempotent).
pub fn rewrite_stale_art(url: &str) -> Option<String> {
    url.contains(OLD_ART)
        .then(|| url.replacen(OLD_ART, NEW_ART, 1))
}

/// A key the owner may write: one plain segment, so it is a sub-key and never a path.
fn plain_key(key: &str) -> bool {
    !key.is_empty() && !key.contains(['.', '\0']) && !key.starts_with("__")
}

/// An appId is numeric (T-80-08), which also keeps it a single dot-path segment.
fn numeric_app_id(app_id: &str) -> bool {
    !app_id.is_empty() && app_id.len() <= 20 && app_id.bytes().all(|b| b.is_ascii_digit())
}

/// The `steam_metadata` store, opened through the shared host.
pub(crate) struct Metadata {
    store: Arc<Store>,
    clock: Arc<dyn Clock>,
}

impl Metadata {
    pub(crate) fn open(
        host: &StoreHost,
        user_data: &Path,
        clock: Arc<dyn Clock>,
    ) -> io::Result<Metadata> {
        let store = host.open_cache(&user_data.join("store_cache"), STEAM_METADATA)?;
        Ok(Metadata { store, clock })
    }

    /// The entry for `app_id`, when it is an object.
    pub(crate) fn entry(&self, app_id: &str) -> Option<Json> {
        if !numeric_app_id(app_id) {
            return None;
        }
        match self.store.get(app_id) {
            Some(entry @ Json::Obj(_)) => Some(entry),
            _ => None,
        }
    }

    /// Every `(appId, entry)` in file order, without the envelope and the timestamp bookkeeping
    /// (`CacheStore.entries()`).
    pub(crate) fn entries(&self) -> Vec<(String, Json)> {
        self.store
            .snapshot()
            .into_iter()
            .filter(|(k, _)| k != "__timestamp" && !k.starts_with("__timestamp."))
            .collect()
    }

    /// Writes `<app_id>.<key>` and the entry's timestamp. Refused (`InvalidInput`) for an appId that is
    /// not numeric, a key that is not one plain segment, or an entry that is not there.
    pub(crate) fn set_subkey(&self, app_id: &str, key: &str, value: Json) -> io::Result<()> {
        if !numeric_app_id(app_id) || !plain_key(key) {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "not a metadata sub-key",
            ));
        }
        if self.entry(app_id).is_none() {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "no metadata entry to write into",
            ));
        }
        if self.store.read_only().is_some() {
            return Ok(());
        }
        self.store.set(&format!("{app_id}.{key}"), value)?;
        self.stamp(app_id)
    }

    /// The entry's `__timestamp.<appId>`, as `CacheStore.set` writes it.
    fn stamp(&self, app_id: &str) -> io::Result<()> {
        let stamp = Json::Str(js_date_string(self.clock.now_ms() as i64));
        self.store.set(&format!("__timestamp.{app_id}"), stamp)
    }

    /// An existing entry gets each of `keys` as a dot-path write, in the order given (an existing key keeps
    /// its place, a new one goes last, as a JS spread does), then one timestamp. An absent entry gets
    /// `base_if_absent` with `keys` set on it, as one entry.
    pub(crate) fn write_entry_or_subkeys(
        &self,
        app_id: &str,
        base_if_absent: Json,
        keys: Vec<(&'static str, Json)>,
    ) -> io::Result<()> {
        if !numeric_app_id(app_id) || keys.iter().any(|(k, _)| !plain_key(k)) {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "not a metadata sub-key",
            ));
        }
        if self.store.read_only().is_some() {
            return Ok(());
        }
        if self.entry(app_id).is_some() {
            for (key, value) in keys {
                self.store.set(&format!("{app_id}.{key}"), value)?;
            }
        } else {
            let mut entry = match base_if_absent {
                Json::Obj(o) => o,
                _ => Obj::new(),
            };
            for (key, value) in keys {
                entry.insert_js(key, value);
            }
            self.store.set(app_id, Json::Obj(entry))?;
        }
        self.stamp(app_id)
    }

    /// Removes `<app_id>.<key>` and re-stamps the entry. `Ok(false)` when the entry or the key is not
    /// there (nothing is written).
    pub(crate) fn remove_subkey(&self, app_id: &str, key: &str) -> io::Result<bool> {
        if !numeric_app_id(app_id) || !plain_key(key) {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "not a metadata sub-key",
            ));
        }
        if self.store.read_only().is_some() {
            return Ok(false);
        }
        match self.entry(app_id) {
            Some(Json::Obj(o)) if o.get(key).is_some() => {}
            _ => return Ok(false),
        }
        self.store.remove(&format!("{app_id}.{key}"))?;
        self.stamp(app_id)?;
        Ok(true)
    }
}

impl Owner {
    /// `steam_metadata[app_id][key] = value` as one dot-path write that keeps the entry's key order and
    /// every other key, then the entry's timestamp. `Ok(false)` when the store is unavailable (it was
    /// not readable at open) or refuses writes; an error when the entry is absent or the names are not
    /// plain (the owner never fabricates an entry).
    pub fn set_metadata_subkey(&self, app_id: &str, key: &str, value: Json) -> io::Result<bool> {
        match &self.inner.persist.metadata {
            Some(meta) => meta.set_subkey(app_id, key, value).map(|()| true),
            None => Ok(false),
        }
    }

    /// The Mac arch ops' write: `keys` onto the entry as dot-path writes in the order given when the app has
    /// an entry, and onto `base_if_absent` as one new entry when it has none (the TS
    /// `set(appId, {...(existing ?? base), ...keys})`). `Ok(false)` when the store is unavailable.
    pub fn write_metadata_entry_or_subkeys(
        &self,
        app_id: &str,
        base_if_absent: Json,
        keys: Vec<(&'static str, Json)>,
    ) -> io::Result<bool> {
        match &self.inner.persist.metadata {
            Some(meta) => meta
                .write_entry_or_subkeys(app_id, base_if_absent, keys)
                .map(|()| true),
            None => Ok(false),
        }
    }

    /// Drops one sub-key of an existing `steam_metadata` entry (the key the TS spread left out).
    pub fn remove_metadata_subkey(&self, app_id: &str, key: &str) -> io::Result<bool> {
        match &self.inner.persist.metadata {
            Some(meta) => meta.remove_subkey(app_id, key),
            None => Ok(false),
        }
    }

    /// The `steam_metadata` entry for `app_id`, when the store is readable and holds one.
    pub fn metadata_entry(&self, app_id: &str) -> Option<Json> {
        self.inner.persist.metadata.as_ref()?.entry(app_id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_art_rewrite_is_first_occurrence_only_and_idempotent() {
        let old = "https://example.invalid/apps/1000/capsule_616x353.jpg";
        let new = rewrite_stale_art(old).expect("rewritten");
        assert_eq!(new, "https://example.invalid/apps/1000/library_600x900.jpg");
        assert_eq!(
            rewrite_stale_art(&new),
            None,
            "a migrated URL is left alone"
        );
        assert_eq!(rewrite_stale_art(""), None);
        let twice = format!("{OLD_ART}/{OLD_ART}");
        assert_eq!(
            rewrite_stale_art(&twice),
            Some(format!("{NEW_ART}/{OLD_ART}"))
        );
    }

    #[test]
    fn only_plain_keys_and_numeric_app_ids_are_writable() {
        assert!(plain_key("art_square"));
        assert!(plain_key("forcedWindowsViaBottle"));
        for bad in ["", "a.b", "__timestamp", "__internal__", "a\0b"] {
            assert!(!plain_key(bad), "{bad:?}");
        }
        assert!(numeric_app_id("1000"));
        for bad in ["", "10a", "1.0", "-1", "123456789012345678901"] {
            assert!(!numeric_app_id(bad), "{bad:?}");
        }
    }
}
