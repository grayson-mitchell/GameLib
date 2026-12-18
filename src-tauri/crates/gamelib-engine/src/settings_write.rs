//! The one Rust settings writer (98.1-01). Not yet implemented: every write is refused.

use serde_json::Value;

use crate::config::SettingsFacts;
use crate::ctx::EngineCtx;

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
pub fn set_setting(
    _ctx: &EngineCtx,
    _facts: &SettingsFacts,
    _app_name: &str,
    _key: &str,
    _value: Option<&Value>,
) -> Result<SettingWritten, WriteRefusal> {
    Err(WriteRefusal::Io)
}
