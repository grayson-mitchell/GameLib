//! Replays every `golden/protected_roots` case against `gamelib_safety::protected_roots_for` (98.2-03).
//!
//! The goldens are recorded from the real TypeScript `protectedRootsFor` by `src/backend/testUtils/protectedRootsOracle`. They
//! hold `/`-separated paths; on a Windows host the answer's separators are rewritten to `/` before the compare, as the
//! recorder does, and the Windows separator itself is held by the `cfg(windows)` test below.

use std::fs;
use std::path::PathBuf;

use gamelib_safety::{protected_roots_for, RootInputs};
use serde_json::Value;

/// The fewest cases the family may hold. The replay fails below it, and so does the manifest's floor, so deleting goldens (or
/// lowering the JSON alone) cannot turn the replay vacuous. Raise it with the case table.
const CASE_FLOOR: usize = 11;

fn family_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/golden/protected_roots")
}

fn read_json(path: &PathBuf) -> Value {
    serde_json::from_str(&fs::read_to_string(path).unwrap()).unwrap()
}

fn inputs(golden: &Value) -> RootInputs {
    let inputs = &golden["inputs"];
    // Every input carries the host's separators, as the real ones do (Windows answers the home folder and writes a
    // picked setting with `\`). That is what lets the list drop a setting that repeats a folder it derives from the
    // home: with a `/` home, the derived `home\Desktop` and the setting `\home\me\Desktop` differ as text and both
    // stay. A no-op on unix.
    let host = |text: &str| text.replace('/', std::path::MAIN_SEPARATOR_STR);
    let path = |key: &str| PathBuf::from(host(inputs[key].as_str().expect(key)));
    let setting = |key: &str| inputs[key].as_str().map(host);
    RootInputs {
        user_home: path("userHome"),
        app_folder: path("appFolder"),
        default_install_path: setting("defaultInstallPath"),
        shared_wine_prefix: setting("sharedWinePrefix"),
    }
}

fn portable(root: String) -> String {
    root.replace(std::path::MAIN_SEPARATOR, "/")
}

#[test]
fn every_recorded_case_replays() {
    let dir = family_dir();
    let manifest = read_json(&dir.join("MANIFEST.json"));
    let mut names: Vec<String> = fs::read_dir(&dir)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .filter(|name| name != "MANIFEST.json" && name.ends_with(".json"))
        .collect();
    names.sort();

    assert!(
        names.len() >= CASE_FLOOR,
        "{} cases, floor {CASE_FLOOR}",
        names.len()
    );
    assert_eq!(manifest["count"].as_u64(), Some(names.len() as u64));
    assert_eq!(manifest["floor"].as_u64(), Some(CASE_FLOOR as u64));

    for name in names {
        let golden = read_json(&dir.join(&name));
        let expected: Vec<String> = golden["roots"]
            .as_array()
            .expect("roots")
            .iter()
            .map(|root| root.as_str().expect("a root").to_owned())
            .collect();
        let actual: Vec<String> = protected_roots_for(&inputs(&golden))
            .into_iter()
            .map(portable)
            .collect();
        assert_eq!(actual, expected, "{name}");
    }
}

#[cfg(windows)]
#[test]
fn a_windows_home_yields_backslash_roots() {
    let roots = protected_roots_for(&RootInputs {
        user_home: PathBuf::from(r"C:\Users\x"),
        app_folder: PathBuf::from(r"C:\Users\x\AppData\Roaming\GameLib"),
        default_install_path: None,
        shared_wine_prefix: None,
    });
    assert_eq!(
        roots,
        [
            r"C:\Users\x",
            r"C:\Users\x\AppData\Roaming\GameLib",
            r"C:\Users\x\Games\GameLib",
            r"C:\Users\x\Games\GameLib\Prefixes",
            r"C:\Users\x\Games\GameLib\Prefixes\default",
            r"C:\Users\x\Games\GameLib\Prefixes\shared",
            r"C:\Users\x\Desktop",
            r"C:\Users\x\Documents",
            r"C:\Users\x\Downloads",
            r"C:\Users\x\Applications",
        ]
    );
}
