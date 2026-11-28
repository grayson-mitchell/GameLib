//! One library entry, held as ordered JSON (D-10).
//!
//! An entry is a [`Json::Obj`], never a `serde_json::Value` or a serde struct: key order is part of the
//! bytes of `steam_library.json`, and the breadcrumb keys (`steamResumePending`,
//! `steamResumeTargetSteamappsDir`, `steamResumeInstalldir`, `steamResumeInstalledAtStart`) are not in
//! alphabetical order.

use gamelib_store::json::Json;

/// The entry's appId (`app_name`), when it has one.
pub fn app_id_of(entry: &Json) -> Option<&str> {
    entry.get("app_name").and_then(Json::as_str)
}
