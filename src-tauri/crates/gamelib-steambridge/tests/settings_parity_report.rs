//! 97.3-03: the merged global settings as value-free lines, for the live gate's settings comparison (UAT item 9, 97.3-20).
//!
//! `merged_settings_report` reads the `config.json` that `GAMELIB_PARITY_CONFIG` names, copies it into a temp profile, runs
//! `global_settings_merged` over it and prints one line per top-level key, sorted: `<key> <first 12 hex of the sha256 of the
//! canonical JSON value, the temp profile's path replaced by ~>`. No value is printed and nothing is written outside the temp
//! profile. Its twin, `src/backend/__tests__/settingsParityReport.test.ts`, prints the same lines from the TypeScript
//! `getSettings()`; the two outputs are compared by `diff`.
//!
//! Run (`--ignored`, because it needs an operator's config):
//! `GAMELIB_PARITY_CONFIG=/path/to/config.json cargo test -p gamelib-steambridge --test settings_parity_report -- --ignored --nocapture`
//!
//! A named real-profile arm of the two-profile rule: the legacy-key defect only arms on a populated profile.

use std::sync::Arc;

use gamelib_core::clock::SystemClock;
use gamelib_core::shutdown::Shutdown;
use gamelib_engine::config::{global_settings_merged, SettingsFacts};
use gamelib_engine::ctx::{EngineCtx, EnginePaths, Platform};
use gamelib_store::host::StoreHost;
use serde_json::Value;
use sha2::{Digest, Sha256};

/// `value` with every object's keys sorted, as compact JSON.
fn canonical(value: &Value) -> String {
    match value {
        Value::Object(map) => {
            let mut keys: Vec<&String> = map.keys().collect();
            keys.sort();
            let members: Vec<String> = keys
                .into_iter()
                .map(|k| format!("{}:{}", Value::String(k.clone()), canonical(&map[k])))
                .collect();
            format!("{{{}}}", members.join(","))
        }
        Value::Array(items) => {
            let members: Vec<String> = items.iter().map(canonical).collect();
            format!("[{}]", members.join(","))
        }
        other => other.to_string(),
    }
}

fn platform() -> Platform {
    if cfg!(target_os = "macos") {
        Platform::Mac
    } else if cfg!(windows) {
        Platform::Windows
    } else {
        Platform::Linux
    }
}

#[test]
#[ignore = "needs GAMELIB_PARITY_CONFIG, the config.json to report on"]
fn merged_settings_report() {
    let Some(source) = std::env::var_os("GAMELIB_PARITY_CONFIG") else {
        println!("settings parity report skipped: GAMELIB_PARITY_CONFIG is not set");
        return;
    };
    let root = tempfile::tempdir().expect("temp profile");
    let home = root.path().to_path_buf();
    std::fs::copy(&source, home.join("config.json"))
        .expect("copy the named config into the temp profile");
    let ctx = EngineCtx::new(
        Arc::new(StoreHost::new()),
        Arc::new(SystemClock),
        platform(),
        EnginePaths {
            tools_path: home.join("tools"),
            user_data: home.clone(),
            app_folder: home.clone(),
            user_home: home.clone(),
            temp: home.join("tmp"),
        },
        Shutdown::new(),
    );
    let facts = SettingsFacts {
        is_flatpak: std::env::var("FLATPAK_ID").is_ok_and(|v| !v.is_empty()),
        steam_root_default: None,
        program_files_x86: std::env::var("PROGRAMFILES(X86)").ok(),
    };
    let merged = global_settings_merged(&ctx, &facts);
    let home_text = home.to_string_lossy().into_owned();
    let mut lines: Vec<String> = merged
        .iter()
        .map(|(key, value)| {
            let text = canonical(value).replace(&home_text, "~");
            let digest = Sha256::digest(text.as_bytes());
            let hex: String = digest.iter().map(|b| format!("{b:02x}")).collect();
            format!("{key} {}", &hex[..12])
        })
        .collect();
    lines.sort();
    println!("--- settings parity report (rust) ---");
    for line in &lines {
        println!("{line}");
    }
    assert!(!lines.is_empty(), "the merged settings are empty");
}
