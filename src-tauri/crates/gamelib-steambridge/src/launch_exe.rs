//! `resolveBridgeLaunchExe` (`bridge/launchTarget.ts`): the absolute path of a bridge title's Windows launch
//! executable, as `runWineCommand`'s first argument takes it.
//!
//! 95-01 wires the stored-target arm only: the persisted `bridge.launchTarget` joined under the title's
//! bridge bottle (`steamapps/common/<sanitised installdir>`), backslash segments split. That is the TS
//! offline arm and its last fallback. 95-09 puts the anonymous-PICS and open-session arms in front of it.
//!
//! The stored record came from PICS, so it is untrusted (T-95-01): the appId must be digits, the installdir
//! goes through the install crate's `sanitize_installdir_from` (denylist and containment), and an executable
//! with a `..` segment, a drive colon or a NUL answers `None`, never a path outside the bottle. Every refusal
//! answers `None` and logs nothing about the record (T-28-04).

use std::path::PathBuf;

use gamelib_steaminstall::bridge_facts::{
    bottle_steamapps_dir, bridge_bottle_name_for, find_bridge_install_bottle,
};
use gamelib_steaminstall::location::{sanitize_installdir_from, InstalldirSource};

use crate::ports::BridgeCtx;
use crate::verdict::{parse_bridge_verdict, LaunchTarget};

/// `NUMERIC_APP_ID` (`/^\d+$/`): any run of ASCII digits.
fn numeric_app_id(app_id: &str) -> bool {
    !app_id.is_empty() && app_id.bytes().all(|b| b.is_ascii_digit())
}

/// The stored `.bridge.launchTarget` of `app_id`, `None` for no record, a record that fails the shape, or
/// a record without a target. A falsy record (`null`, `false`, `0`, `""`) is absent, as `readBridgeVerdict`
/// reads it.
fn stored_launch_target(ctx: &BridgeCtx, app_id: &str) -> Option<LaunchTarget> {
    let raw = ctx.store.bridge_record(app_id)?;
    let truthy = match &raw {
        serde_json::Value::Null => false,
        serde_json::Value::Bool(b) => *b,
        serde_json::Value::Number(n) => n.as_f64().is_some_and(|f| f != 0.0 && !f.is_nan()),
        serde_json::Value::String(s) => !s.is_empty(),
        serde_json::Value::Array(_) | serde_json::Value::Object(_) => true,
    };
    if !truthy {
        return None;
    }
    let parsed = parse_bridge_verdict(&raw);
    if parsed.is_none() {
        log::warn!(
            "resolveBridgeLaunchExe: appId {app_id} -- stored bridge verdict failed shape validation, treating as never-scanned"
        );
    }
    parsed?.launch_target
}

/// The executable's segments: PICS writes Windows separators (`Binaries\Win32\XComGame.exe`), and some
/// titles write `/`, so both split. An empty or `.` segment is dropped (what Node's `join` collapses); a
/// `..` segment, a drive colon or a NUL refuses the whole executable.
fn executable_segments(executable: &str) -> Option<Vec<&str>> {
    let mut out = Vec::new();
    for segment in executable.split(['\\', '/']) {
        if segment.is_empty() || segment == "." {
            continue;
        }
        if segment == ".." || segment.contains([':', '\0']) {
            return None;
        }
        out.push(segment);
    }
    if out.is_empty() {
        None
    } else {
        Some(out)
    }
}

/// The absolute path of `app_id`'s launch executable under its bridge bottle, from the stored launch
/// target. `None` for a non-numeric appId, no stored target, an unsafe installdir or executable.
///
/// `offline` is the caller's "no network at launch" flag. The stored-target arm is the same either way, so
/// it changes nothing here; 95-09's PICS arms read it to skip the CM connect.
pub fn resolve_launch_exe(ctx: &BridgeCtx, app_id: &str, offline: bool) -> Option<PathBuf> {
    let _ = offline;
    if !numeric_app_id(app_id) {
        log::warn!("resolveBridgeLaunchExe: rejected a non-numeric appId");
        return None;
    }
    let target = stored_launch_target(ctx, app_id)?;
    let segments = executable_segments(&target.executable)?;
    // `resolveBridgeBottleName`: the bottle an existing install lives in, else the per-game bottle its own
    // install will create. Every `getBridgeBottleSettings` arm (DRM runner, fallback engine, stock) keeps
    // this name.
    let home = &ctx.paths.user_home;
    let bottle =
        find_bridge_install_bottle(home, app_id).or_else(|| bridge_bottle_name_for(app_id))?;
    let steamapps = bottle_steamapps_dir(home, &bottle);
    let installdir = match sanitize_installdir_from(
        InstalldirSource::Pics,
        Some(&target.installdir),
        app_id,
        &steamapps,
    ) {
        Ok(installdir) => installdir,
        Err(_) => {
            log::warn!("resolveBridgeLaunchExe: rejected an unsafe installdir");
            return None;
        }
    };
    let mut path = steamapps.join("common").join(installdir);
    for segment in segments {
        path.push(segment);
    }
    Some(path)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ports::{BridgePaths, BridgeStore};
    use serde_json::{json, Value};
    use std::collections::BTreeMap;
    use std::fs;
    use std::path::Path;
    use std::sync::{Arc, Mutex};

    /// A store scripted from a map of appId to `.bridge` record.
    struct Scripted(Mutex<BTreeMap<String, Value>>);

    impl BridgeStore for Scripted {
        fn bridge_record(&self, app_id: &str) -> Option<Value> {
            self.0.lock().unwrap().get(app_id).cloned()
        }
        fn replace_bridge_record(
            &self,
            _app_id: &str,
            _record: Option<Value>,
        ) -> Result<bool, String> {
            Err("read-only".to_string())
        }
    }

    fn ctx_with(home: &Path, records: &[(&str, Value)]) -> BridgeCtx {
        let map = records
            .iter()
            .map(|(id, record)| (id.to_string(), record.clone()))
            .collect();
        BridgeCtx {
            store: Arc::new(Scripted(Mutex::new(map))),
            paths: BridgePaths {
                user_home: home.to_path_buf(),
                built_shim86: home.join("steam_api.dll"),
                built_shim64: home.join("steam_api64.dll"),
            },
            scans: Arc::new(crate::prod::InProcessScans),
            cm: Arc::new(gamelib_steaminstall::prod::ServicesInstallCm),
        }
    }

    fn target(executable: &str, installdir: &str) -> Value {
        json!({ "launchTarget": { "executable": executable, "installdir": installdir } })
    }

    fn bottles(home: &Path) -> PathBuf {
        ["Library", "Application Support", "CrossOver", "Bottles"]
            .iter()
            .fold(home.to_path_buf(), |p, s| p.join(s))
    }

    /// The per-game bottle's `steamapps`, where no bottle exists yet (the default Steam root).
    fn default_steamapps(home: &Path, bottle: &str) -> PathBuf {
        bottles(home)
            .join(bottle)
            .join("drive_c")
            .join("Program Files (x86)")
            .join("Steam")
            .join("steamapps")
    }

    #[test]
    fn the_stored_target_joins_under_the_per_game_bottle_with_backslashes_split() {
        let home = tempfile::tempdir().unwrap();
        let ctx = ctx_with(
            home.path(),
            &[("200510", target("Binaries\\Win32\\XComGame.exe", "XCOM"))],
        );
        let exe = resolve_launch_exe(&ctx, "200510", true).expect("a path");
        let expected = default_steamapps(home.path(), "GameLibSteamBridge-200510")
            .join("common")
            .join("XCOM")
            .join("Binaries")
            .join("Win32")
            .join("XComGame.exe");
        assert_eq!(exe, expected);
    }

    #[test]
    fn a_forward_slash_executable_splits_the_same_way() {
        let home = tempfile::tempdir().unwrap();
        let ctx = ctx_with(home.path(), &[("70", target("bin/./game.exe", "G"))]);
        let exe = resolve_launch_exe(&ctx, "70", false).expect("a path");
        assert_eq!(
            exe,
            default_steamapps(home.path(), "GameLibSteamBridge-70")
                .join("common")
                .join("G")
                .join("bin")
                .join("game.exe")
        );
    }

    #[test]
    fn the_legacy_shared_bottle_is_used_when_it_holds_the_manifest() {
        let home = tempfile::tempdir().unwrap();
        let legacy = bottles(home.path()).join("GameLibSteamBridge");
        fs::create_dir_all(&legacy).unwrap();
        fs::write(legacy.join("cxbottle.conf"), "").unwrap();
        let steamapps = default_steamapps(home.path(), "GameLibSteamBridge");
        fs::create_dir_all(&steamapps).unwrap();
        fs::write(steamapps.join("appmanifest_70.acf"), "").unwrap();
        let ctx = ctx_with(home.path(), &[("70", target("g.exe", "G"))]);
        let exe = resolve_launch_exe(&ctx, "70", true).expect("a path");
        assert_eq!(exe, steamapps.join("common").join("G").join("g.exe"));
    }

    #[test]
    fn an_absent_record_answers_none() {
        let home = tempfile::tempdir().unwrap();
        let ctx = ctx_with(home.path(), &[]);
        assert!(resolve_launch_exe(&ctx, "70", true).is_none());
    }

    #[test]
    fn a_record_without_a_target_or_a_falsy_record_answers_none() {
        let home = tempfile::tempdir().unwrap();
        let ctx = ctx_with(
            home.path(),
            &[
                ("1", json!({ "steamApi": "x86" })),
                ("2", Value::Null),
                ("3", json!(false)),
            ],
        );
        for id in ["1", "2", "3"] {
            assert!(resolve_launch_exe(&ctx, id, true).is_none(), "{id}");
        }
    }

    #[test]
    fn an_unparseable_record_answers_none() {
        let home = tempfile::tempdir().unwrap();
        let ctx = ctx_with(
            home.path(),
            &[
                (
                    "1",
                    json!({ "steamApi": "arm", "launchTarget": { "executable": "a.exe", "installdir": "G" } }),
                ),
                ("2", json!([1, 2])),
                ("3", target("", "G")),
            ],
        );
        for id in ["1", "2", "3"] {
            assert!(resolve_launch_exe(&ctx, id, true).is_none(), "{id}");
        }
    }

    #[test]
    fn a_non_numeric_app_id_answers_none() {
        let home = tempfile::tempdir().unwrap();
        let ctx = ctx_with(
            home.path(),
            &[("7x", target("g.exe", "G")), ("", target("g.exe", "G"))],
        );
        for id in ["7x", "", "../70", "70 "] {
            assert!(resolve_launch_exe(&ctx, id, true).is_none(), "{id:?}");
        }
    }

    #[test]
    fn an_unsafe_installdir_answers_none() {
        let home = tempfile::tempdir().unwrap();
        for bad in ["..", "../escape", "a/b", "a\\b", "C:", "x\u{0}y", "\"q\""] {
            let ctx = ctx_with(home.path(), &[("70", target("g.exe", bad))]);
            assert!(
                resolve_launch_exe(&ctx, "70", true).is_none(),
                "installdir {bad:?}"
            );
        }
    }

    #[test]
    fn an_unsafe_executable_answers_none() {
        let home = tempfile::tempdir().unwrap();
        for bad in [
            "..\\..\\x.exe",
            "bin\\..\\x.exe",
            "C:\\Windows\\x.exe",
            ".\\",
            "\\",
        ] {
            let ctx = ctx_with(home.path(), &[("70", target(bad, "G"))]);
            assert!(
                resolve_launch_exe(&ctx, "70", true).is_none(),
                "executable {bad:?}"
            );
        }
    }
}
