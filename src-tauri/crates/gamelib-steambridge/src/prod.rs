//! The Tauri-free production port implementations (95-01).
//!
//! | Port | Production |
//! | --- | --- |
//! | [`BridgeStore`] | [`OwnerBridgeStore`]: the installed `gamelib_steamlib` owner's `steam_metadata` entry |
//!
//! A Rust write touches only the `.bridge` sub-record of the entry (`set_metadata_subkey(app, "bridge",
//! ..)` and `remove_metadata_subkey`), never the whole `steam_metadata` entry (Pitfall 5): the entry's other
//! members are the sidecar's and the owner's.
//!
//! Secret hygiene (T-28-04): failures carry fixed codes; nothing is logged.

use gamelib_steamlib::owner::Owner;
use gamelib_store::json::Json;
use serde_json::Value;

use crate::ports::BridgeStore;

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
