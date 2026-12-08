//! The Tauri-free production port implementations (95-01).
//!
//! | Port | Production |
//! | --- | --- |
//! | [`BridgeStore`] | [`OwnerBridgeStore`]: the installed `gamelib_steamlib` owner's `steam_metadata` entry |
//! | [`PeScans`] | [`InProcessScans`]: `gamelib_scan::dispatch`, in process (D-17) |
//! | `InstallCm` | `gamelib_steaminstall::prod::ServicesInstallCm`, wired by the shell (nothing opened at build) |
//!
//! A Rust write touches only the `.bridge` sub-record of the entry (`set_metadata_subkey(app, "bridge",
//! ..)` and `remove_metadata_subkey`), never the whole `steam_metadata` entry (Pitfall 5): the entry's other
//! members are the sidecar's and the owner's.
//!
//! Secret hygiene (T-28-04): failures carry fixed codes; nothing is logged.

use std::path::Path;

use gamelib_steamlib::owner::Owner;
use gamelib_store::json::Json;
use serde_json::{json, Value};

use crate::ports::{BridgeStore, PeScans};

/// What a write answers when the owner is not installed yet.
pub const NOT_READY: &str = "steambridge:not-ready";

/// What a write answers when the owner refused it.
pub const STORE_WRITE: &str = "steambridge:store-write";

fn owner() -> Option<Owner> {
    gamelib_steamlib::dispatch::facade::current()
}

/// [`BridgeStore`] over the 89 owner (`gamelib_steamlib`) the shell installed. Before the owner is
/// installed every read answers absent.
pub struct OwnerBridgeStore;

impl BridgeStore for OwnerBridgeStore {
    fn bridge_record(&self, app_id: &str) -> Option<Value> {
        owner()?
            .metadata_entry(app_id)?
            .to_value()
            .get("bridge")
            .cloned()
    }

    fn replace_bridge_record(&self, app_id: &str, record: Option<Value>) -> Result<bool, String> {
        let owner = owner().ok_or_else(|| NOT_READY.to_string())?;
        if owner.metadata_entry(app_id).is_none() {
            return Ok(false);
        }
        match record {
            Some(record) => owner
                .set_metadata_subkey(app_id, "bridge", Json::from(record))
                .map_err(|_| STORE_WRITE.to_string()),
            None => owner
                .remove_metadata_subkey(app_id, "bridge")
                .map(|_| true)
                .map_err(|_| STORE_WRITE.to_string()),
        }
    }
}

/// What a scan answers for a path that is not valid UTF-8 (it cannot cross the scan's JSON arguments).
pub const NON_UTF8_PATH: &str = "steambridge:non-utf8-path";

/// [`PeScans`] over `gamelib_scan::dispatch`, called in process: no rustInvoke hop, no process and no wait
/// beyond the scan's own file reads (D-17).
pub struct InProcessScans;

fn utf8(path: &Path) -> Result<&str, String> {
    path.to_str().ok_or_else(|| NON_UTF8_PATH.to_string())
}

impl PeScans for InProcessScans {
    fn steam_api_imports(&self, exe: &Path, app_id: &str) -> Result<Value, String> {
        gamelib_scan::dispatch(
            "scan_steam_api_imports",
            &[json!({ "exePath": utf8(exe)?, "appId": app_id })],
        )
    }

    fn pe_imported_dlls(&self, exe: &Path) -> Result<Value, String> {
        gamelib_scan::dispatch("scan_pe_imported_dlls", &[json!({ "exePath": utf8(exe)? })])
    }

    fn contained_real(&self, path: &Path, root: &Path) -> Result<Value, String> {
        gamelib_scan::dispatch(
            "scan_contained_real",
            &[json!({ "path": utf8(path)?, "rootDir": utf8(root)? })],
        )
    }

    fn steam_drm(&self, exe: &Path) -> Result<Value, String> {
        gamelib_scan::dispatch("scan_steam_drm", &[json!({ "exePath": utf8(exe)? })])
    }

    fn steamstub_section(&self, exe: &Path) -> Result<Value, String> {
        gamelib_scan::dispatch(
            "scan_steamstub_section",
            &[json!({ "exePath": utf8(exe)? })],
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn in_process_scans_answer_the_scan_channels_json() {
        let dir = tempfile::tempdir().expect("temp dir");
        let exe = dir.path().join("Game.exe");
        std::fs::write(&exe, b"MZ not a real pe").expect("write");
        let wrapper = InProcessScans.steamstub_section(&exe).expect("answered");
        assert!(wrapper.get("drmWrapper").is_some(), "{wrapper}");
        let drm = InProcessScans.steam_drm(&exe).expect("answered");
        assert!(drm.get("cegMarkers").is_some(), "{drm}");
        let real = InProcessScans
            .contained_real(&exe, dir.path())
            .expect("answered");
        assert!(real.get("real").is_some(), "{real}");
        let imports = InProcessScans
            .steam_api_imports(&exe, "1000000")
            .expect("answered");
        assert!(imports.get("status").is_some(), "{imports}");
        let dlls = InProcessScans.pe_imported_dlls(&exe).expect("answered");
        assert!(dlls.get("names").is_some(), "{dlls}");
    }

    #[cfg(unix)]
    #[test]
    fn a_path_that_is_not_utf8_is_refused_with_a_fixed_word() {
        use std::ffi::OsStr;
        use std::os::unix::ffi::OsStrExt;
        let bad = Path::new(OsStr::from_bytes(b"/tmp/\xff.exe"));
        assert_eq!(
            InProcessScans.steam_drm(bad),
            Err(NON_UTF8_PATH.to_string())
        );
    }
}
