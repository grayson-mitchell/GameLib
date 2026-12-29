//! Replays the shortcut name, path and exists goldens recorded from the TypeScript (94-05, 94-07)
//! through the Rust port (94-11): `golden/sanitize` over the npm `sanitize-filename` package,
//! `golden/paths` over `shortcutFiles` and `golden/exists` over the registered `shortcutsExists`
//! channel. A golden is the TS's answer, never a value typed here. A case that disagrees prints its
//! id and both values, and the test fails after every case ran.
//!
//! Every slice has a floor: a manifest count the directory does not match, or a count under the
//! floor, fails the test instead of letting an empty or truncated case set pass.
//!
//! `golden/windows/deltas.json` (quick 261128-810) records one windows delta: a REG_SZ value is read
//! literally, so `reg-sz-keeps-percent-literal` also replays with its data plus `\10%`, and a gate fails
//! when a recorded REG_SZ with a percent sign has no delta or a delta names anything else.
//!
//! `golden/paths/deltas.json` and `golden/exists/deltas.json` (quick 261129-cn1) record the one answer the
//! Rust changes on purpose: a title that `sanitize_filename` reduces to nothing (`CON`, `...`) names its files
//! by the game's sanitized app name, where the TS joined the empty name into a stem-less `.desktop`, `.lnk` or
//! `.app` that two such games then shared. The recorded case files stay as the TS wrote them (its oracle was
//! deleted in 94-24), the delta case replays against the new answer, and every other case replays against the
//! TS's while being given a different app name, which proves the fallback fires only on an empty stem. A gate
//! holds each delta set equal to the cases whose recorded name sanitizes to nothing. The downstream slices
//! (`text`, `windows`, `remove`) carry their own `stem-deltas.json`, replayed in their own tests.
//!
//! `golden/exists/proof-deltas.json` (quick 261204-oyh) records the answers the creation proofs change. The
//! ops now count a shortcut only when the proof removal uses attributes it to GameLib, and the oracle seeded
//! bare items GameLib did not write (an empty file, a bundle with no `run.sh`, a link to the menu path), so 45
//! of its 47 `true` answers become `false`; only a macOS Desktop link to the bundle path is proven by its
//! target alone. Arm 1 (`exists_replays_every_shortcuts_exist_golden`) is unchanged: it still replays all 58 TS
//! answers through `shortcuts_exist_at` with the bare presence test, pinning path selection and title gating.
//! Arm 2 replays every case, seeded the same way, through the production `shortcuts_proven_at` against the
//! delta's answer. Arm 3 writes each delta case's menu item as GameLib writes it and answers `true`, which shows
//! the delta is about ownership, not path selection. A gate holds the delta set to a rule over the goldens' own
//! inputs: every recorded `true` except a macOS Desktop symlink.
//!
//! Every case builds a fresh `FakeHome`, so nothing reads or writes the operator's real profile.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};

use gamelib_core::process::SpecOutput;
use gamelib_shortcuts::ctx::{Platform, ShortcutPaths};
use gamelib_shortcuts::exists::{shortcut_path_present, shortcuts_exist_at, shortcuts_proven_at};
use gamelib_shortcuts::linux::write_desktop_file;
use gamelib_shortcuts::mac::write_mac_app;
use gamelib_shortcuts::paths::shortcut_files;
use gamelib_shortcuts::registry::{
    read_windows_shell_folder, windows_desktop_dir, WindowsShellFolder,
};
use gamelib_shortcuts::sanitize::{sanitize_filename, sanitize_utf16};
use gamelib_shortcuts::testing::ScriptedRunner;
use gamelib_testutil::{require_link, FakeHome};
use serde_json::Value;

/// The Desktop folder the oracle's registry answered; nothing is ever created under it.
const REGISTRY_DESKTOP: &str = "Z:\\GameLibOracle\\Desktop";

/// The app name a case that is not a stem delta is replayed with. It must never reach a path: a title that
/// survives sanitizing names its own files.
const REPLAY_APP_NAME: &str = "replayapp";

fn golden_dir(slice: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("fixtures")
        .join("golden")
        .join(slice)
}

/// The JSON text with every lone surrogate escape (`\ud83c` with no partner) replaced by U+FFFD, so
/// `serde_json` (which refuses them) can read a golden that holds a lone surrogate in a text field.
/// The `units` arrays carry the exact code units, and those are what the replay compares.
fn lenient_json(text: &str) -> String {
    let chars: Vec<char> = text.chars().collect();
    let mut out = String::with_capacity(text.len());
    let hex4 = |at: usize| -> Option<u32> {
        let digits: String = chars.get(at..at + 4)?.iter().collect();
        u32::from_str_radix(&digits, 16).ok()
    };
    let mut i = 0;
    while i < chars.len() {
        if chars[i] != '\\' {
            out.push(chars[i]);
            i += 1;
            continue;
        }
        if chars.get(i + 1) != Some(&'u') {
            out.push('\\');
            if let Some(next) = chars.get(i + 1) {
                out.push(*next);
            }
            i += 2;
            continue;
        }
        let unit = hex4(i + 2);
        match unit {
            Some(high) if (0xD800..=0xDBFF).contains(&high) => {
                let low = if chars.get(i + 6) == Some(&'\\') && chars.get(i + 7) == Some(&'u') {
                    hex4(i + 8).filter(|l| (0xDC00..=0xDFFF).contains(l))
                } else {
                    None
                };
                if low.is_some() {
                    out.extend(chars[i..i + 12].iter());
                    i += 12;
                } else {
                    out.push('\u{FFFD}');
                    i += 6;
                }
            }
            Some(low) if (0xDC00..=0xDFFF).contains(&low) => {
                out.push('\u{FFFD}');
                i += 6;
            }
            _ => {
                out.push('\\');
                out.push('u');
                i += 2;
            }
        }
    }
    out
}

struct Cases {
    manifest_count: usize,
    manifest_floor: usize,
    cases: BTreeMap<String, Value>,
}

fn load(slice: &str) -> Cases {
    let dir = golden_dir(slice);
    let manifest: Value = serde_json::from_str(
        &fs::read_to_string(dir.join("MANIFEST.json")).expect("a slice has a MANIFEST.json"),
    )
    .expect("MANIFEST.json is JSON");
    let count = |key: &str| {
        manifest[key]
            .as_u64()
            .unwrap_or_else(|| panic!("{slice}: manifest has no {key}")) as usize
    };
    let mut cases = BTreeMap::new();
    for entry in fs::read_dir(&dir).expect("the slice directory exists") {
        let path = entry.expect("a directory entry").path();
        let name = path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or_default();
        if !name.ends_with(".json")
            || name == "MANIFEST.json"
            || name == "deltas.json"
            || name == "stem-deltas.json"
            || name == "proof-deltas.json"
        {
            continue;
        }
        let text = fs::read_to_string(&path).expect("a golden is readable");
        let value: Value = serde_json::from_str(&lenient_json(&text))
            .unwrap_or_else(|e| panic!("{slice}/{name}: not JSON: {e}"));
        cases.insert(name.trim_end_matches(".json").to_string(), value);
    }
    Cases {
        manifest_count: count("count"),
        manifest_floor: count("floor"),
        cases,
    }
}

impl Cases {
    /// The anti-vacuity gate: the directory matches its manifest and clears its floor.
    fn assert_floor(&self, slice: &str) {
        assert_eq!(
            self.cases.len(),
            self.manifest_count,
            "{slice}: the directory holds {} goldens, the manifest says {}",
            self.cases.len(),
            self.manifest_count
        );
        assert!(
            self.cases.len() >= self.manifest_floor,
            "{slice}: {} goldens is under the floor {}",
            self.cases.len(),
            self.manifest_floor
        );
    }
}

fn units_of(value: &Value) -> Vec<u16> {
    value
        .as_array()
        .expect("units is an array")
        .iter()
        .map(|n| n.as_u64().expect("a code unit") as u16)
        .collect()
}

/// A title the case carries as UTF-16 code units. The path goldens hold no lone surrogate.
fn title_of(units: &[u16]) -> String {
    String::from_utf16(units).expect("a path golden title is valid text")
}

fn platform_of(name: &str) -> Platform {
    match name {
        "darwin" => Platform::Mac,
        "linux" => Platform::Linux,
        "win32" => Platform::Windows,
        other => panic!("a golden names an unknown platform: {other}"),
    }
}

/// The oracle's profile layout, over a fresh `FakeHome`.
struct Profile {
    home: FakeHome,
    paths: ShortcutPaths,
}

impl Profile {
    fn new() -> Profile {
        let home = FakeHome::new("gamelib-shortcuts-golden-");
        let root = home.root().to_path_buf();
        let paths = ShortcutPaths {
            user_home: root.clone(),
            app_data: Some(root.join("AppData").join("Roaming")),
            desktop_dir: Some(root.join("Desktop")),
            icon_folder: root.join(".config").join("GameLib").join("icons"),
            shell_exe: root.join("shell-exe"),
            cwd: root.clone(),
        };
        Profile { home, paths }
    }

    fn root(&self) -> &Path {
        self.home.root()
    }

    fn desktop(&self) -> PathBuf {
        self.root().join("Desktop")
    }

    /// The golden's placeholders, replaced by this profile's own folders.
    fn fill(&self, text: &str) -> String {
        let app_data = self.paths.app_data.clone().unwrap_or_default();
        text.replace("<DESKTOP>", &self.desktop().to_string_lossy())
            .replace("<APPDATA>", &app_data.to_string_lossy())
            .replace("<HOME>", &self.root().to_string_lossy())
    }
}

#[test]
fn sanitize_replays_every_npm_vector() {
    let slice = load("sanitize");
    slice.assert_floor("sanitize");
    let mut failures = Vec::new();
    for (id, case) in &slice.cases {
        let input = units_of(&case["input"]["units"]);
        let want = units_of(&case["output"]["units"]);
        let got = sanitize_utf16(&input);
        if got != want {
            failures.push(format!(
                "{id}: {} units, golden {} (first difference at {:?})",
                got.len(),
                want.len(),
                got.iter().zip(&want).position(|(a, b)| a != b)
            ));
            continue;
        }
        let bytes = String::from_utf16_lossy(&got).len() as u64;
        if Some(bytes) != case["output"]["utf8Bytes"].as_u64() {
            failures.push(format!(
                "{id}: {bytes} UTF-8 bytes, golden {}",
                case["output"]["utf8Bytes"]
            ));
        }
        // The `&str` form agrees wherever the input is valid text.
        if let Ok(text) = String::from_utf16(&input) {
            let got_text = sanitize_filename(&text);
            if got_text.encode_utf16().collect::<Vec<_>>() != want {
                failures.push(format!(
                    "{id}: sanitize_filename disagrees with sanitize_utf16"
                ));
            }
        }
    }
    assert!(
        failures.is_empty(),
        "sanitize mismatches:\n{}",
        failures.join("\n")
    );
}

/// Host separators are not part of the answer on macOS and Linux (the TS joins with `path.join` and
/// the oracle normalises), so those compare with `/` on both sides. Windows compares exactly.
fn same_path(platform: Platform, got: &Path, want: &str) -> bool {
    let got = got.to_string_lossy();
    if platform == Platform::Windows {
        got == want
    } else {
        got.replace('\\', "/") == want.replace('\\', "/")
    }
}

/// The stem deltas recorded beside a slice (`golden/<slice>/deltas.json`, quick 261129-cn1): case id to its
/// reason and the answer the Rust gives on purpose. Only `paths` and `exists` keep theirs in `deltas.json`.
fn recorded_deltas(slice: &str) -> BTreeMap<String, Value> {
    let text = fs::read_to_string(golden_dir(slice).join("deltas.json"))
        .unwrap_or_else(|e| panic!("{slice}/deltas.json: {e}"));
    serde_json::from_str(&text)
        .unwrap_or_else(|e| panic!("{slice}/deltas.json is not an object of cases: {e}"))
}

/// A path split at its last `/` or `\`: the parent with its separator, and the file name.
fn split_last_separator(path: &str) -> (&str, &str) {
    path.split_at(path.rfind(['/', '\\']).map_or(0, |at| at + 1))
}

const STEM_DELTA_REASON: &str = "quick 261129-cn1:";

/// The `paths` deltas are exactly the cases whose recorded name sanitizes to nothing, computed from the
/// goldens' own `sanitized` field and not from the code under test, and each is the recorded path with the
/// file name carrying the app name.
#[test]
fn the_paths_deltas_are_exactly_the_cases_whose_name_sanitizes_to_nothing() {
    let slice = load("paths");
    let deltas = recorded_deltas("paths");
    let want: BTreeSet<&String> = slice
        .cases
        .iter()
        .filter(|(_, case)| case["sanitized"].as_str() == Some(""))
        .map(|(id, _)| id)
        .collect();
    assert!(
        !want.is_empty(),
        "no recorded paths case sanitizes to nothing"
    );
    assert_eq!(deltas.keys().collect::<BTreeSet<_>>(), want);
    for (id, delta) in &deltas {
        let reason = delta["reason"].as_str().unwrap_or_default();
        assert!(
            reason.starts_with(STEM_DELTA_REASON),
            "{id}: reason {reason:?}"
        );
        let app = delta["appName"].as_str().unwrap_or_default();
        assert!(!app.is_empty(), "{id}: an empty appName");
        assert_eq!(
            sanitize_filename(app),
            app,
            "{id}: appName is not a file name"
        );
        for key in ["desktop", "menu"] {
            let (recorded, new) = (&slice.cases[id][key], &delta[key]);
            match (recorded.as_str(), new.as_str()) {
                (None, None) => {
                    assert!(
                        recorded.is_null() && new.is_null(),
                        "{id}: {key} kinds differ"
                    );
                }
                (Some(recorded), Some(new)) => {
                    let (recorded_parent, recorded_name) = split_last_separator(recorded);
                    let (new_parent, new_name) = split_last_separator(new);
                    assert_eq!(new_parent, recorded_parent, "{id}: {key} parent");
                    assert_eq!(
                        new_name,
                        format!("{app}{recorded_name}"),
                        "{id}: {key} name"
                    );
                }
                other => panic!("{id}: {key} is null in only one of the two: {other:?}"),
            }
        }
    }
}

#[test]
fn paths_replay_every_shortcut_files_golden() {
    let slice = load("paths");
    slice.assert_floor("paths");
    let deltas = recorded_deltas("paths");
    let mut failures = Vec::new();
    for (id, case) in &slice.cases {
        let platform = platform_of(case["platform"].as_str().expect("platform"));
        let title = title_of(&units_of(&case["input"]["units"]));
        let profile = Profile::new();
        let registry = case["windowsRegistry"].as_bool().unwrap_or(false);
        let windows_desktop = registry.then(|| PathBuf::from(REGISTRY_DESKTOP));
        // A delta case replays against the recorded new answer and its own app name; every other case against
        // the TS's, given an app name that must never reach a path.
        let delta = deltas.get(id);
        let app_name = delta.map_or(REPLAY_APP_NAME, |d| d["appName"].as_str().expect("appName"));
        let (desktop, menu) = shortcut_files(
            platform,
            &profile.paths,
            &title,
            app_name,
            windows_desktop.as_deref(),
        );
        let recorded = delta.unwrap_or(case);
        for (what, got, want) in [
            ("desktop", desktop, &recorded["desktop"]),
            ("menu", menu, &recorded["menu"]),
        ] {
            match (got, want.as_str()) {
                (None, None) => {}
                (Some(got), Some(want)) => {
                    let want = profile.fill(want);
                    if !same_path(platform, &got, &want) {
                        failures.push(format!("{id}: {what} {} want {want}", got.display()));
                    }
                }
                (got, want) => failures.push(format!("{id}: {what} {got:?} want {want:?}")),
            }
        }
    }
    assert!(
        failures.is_empty(),
        "paths mismatches:\n{}",
        failures.join("\n")
    );
}

/// Makes `link` a symlink to `target`; false when this host cannot (a skip locally, a panic on CI).
fn make_link(target: &Path, link: &Path) -> bool {
    #[cfg(unix)]
    let made = std::os::unix::fs::symlink(target, link);
    #[cfg(windows)]
    let made = if target.is_dir() {
        std::os::windows::fs::symlink_dir(target, link)
    } else {
        std::os::windows::fs::symlink_file(target, link)
    };
    require_link(made, "a shortcut symlink", std::env::var_os("CI").is_some())
}

/// One exists case's inputs: the platform, whether the registry answered, the title and the two
/// disk states the oracle seeded.
struct ExistsCase<'a> {
    platform: Platform,
    registry: bool,
    title: &'a str,
    desktop: &'a str,
    menu: &'a str,
}

/// What `seedTree` does in the oracle: puts the case's disk state in the fake profile. Returns false
/// when a link the case needs could not be made.
fn seed(
    profile: &Profile,
    case: &ExistsCase,
    desktop_file: Option<&Path>,
    menu_file: &Path,
) -> bool {
    let ExistsCase {
        platform,
        registry,
        title,
        desktop,
        menu,
    } = *case;
    if menu == "present" {
        if platform == Platform::Mac {
            fs::create_dir_all(menu_file.join("Contents").join("MacOS")).expect("menu bundle");
        } else {
            fs::create_dir_all(menu_file.parent().expect("a menu parent")).expect("menu dir");
            fs::write(menu_file, "").expect("menu file");
        }
    }
    // With a registry Desktop (win32) the path is synthetic and the presence test answers for it;
    // without one, the decoy `<home>/Desktop/<title>.lnk` is made for real and must not count.
    let target = match desktop_file {
        Some(file) if !(platform == Platform::Windows && registry) => Some(file.to_path_buf()),
        _ if platform == Platform::Windows && !registry && desktop == "file" => {
            Some(profile.desktop().join(format!("{title}.lnk")))
        }
        _ => None,
    };
    let Some(target) = target.filter(|_| desktop != "none") else {
        return true;
    };
    fs::create_dir_all(target.parent().expect("a desktop parent")).expect("desktop dir");
    match desktop {
        "file" => fs::write(&target, "").expect("desktop file"),
        "legacy-bundle" => fs::create_dir_all(target.join("Contents")).expect("legacy bundle"),
        _ => return make_link(menu_file, &target),
    }
    true
}

#[tokio::test]
async fn exists_replays_every_shortcuts_exist_golden() {
    let slice = load("exists");
    slice.assert_floor("exists");
    let deltas = recorded_deltas("exists");
    let paths_slice = load("paths");
    let mut failures = Vec::new();
    let mut replayed = 0usize;
    for (id, case) in &slice.cases {
        let delta = deltas.get(id);
        let app_name = delta.map_or(REPLAY_APP_NAME, |d| d["appName"].as_str().expect("appName"));
        let platform = platform_of(case["platform"].as_str().expect("platform"));
        let registry = case["windowsRegistry"].as_bool().unwrap_or(false);
        let title = case["input"]["title"].as_str();
        let desktop = case["input"]["desktop"].as_str().expect("desktop state");
        let menu = case["input"]["menu"].as_str().expect("menu state");
        let want = case["exists"].as_bool().expect("exists");
        let profile = Profile::new();
        // On Windows the Desktop folder comes from the registry, answered here by the scripted `reg.exe` the
        // oracle's runner scripted: the synthetic folder when it answered, a non-zero exit when it did not.
        let windows_desktop = if platform == Platform::Windows {
            windows_desktop_dir(&reg_runner(registry), &[]).await
        } else {
            None
        };
        assert_eq!(
            windows_desktop,
            (platform == Platform::Windows && registry).then(|| PathBuf::from(REGISTRY_DESKTOP)),
            "{id}: the registry answer"
        );

        if let Some(title) = title.filter(|t| !t.is_empty()) {
            let (desktop_file, menu_file) = shortcut_files(
                platform,
                &profile.paths,
                title,
                app_name,
                windows_desktop.as_deref(),
            );
            let menu_file = menu_file.expect("every platform has a menu path");
            let case = ExistsCase {
                platform,
                registry,
                title,
                desktop,
                menu,
            };
            if !seed(&profile, &case, desktop_file.as_deref(), &menu_file) {
                continue;
            }
        }
        // The oracle answers a Desktop `.lnk` under the synthetic registry folder from a spy, since
        // nothing may be created there; every other path is the real disk.
        let spied = platform == Platform::Windows && registry && desktop == "file";
        let present = |path: &Path| {
            (spied && path.to_string_lossy().starts_with(REGISTRY_DESKTOP))
                || shortcut_path_present(path)
        };
        let got = shortcuts_exist_at(
            platform,
            &profile.paths,
            title,
            app_name,
            windows_desktop.as_deref(),
            &present,
        );
        replayed += 1;
        if got != want {
            failures.push(format!("{id}: {got} want {want}"));
        }
        // A delta case also proves the TS's stem-less files no longer count: with only the paths the TS
        // recorded present (a spy, nothing on disk), the answer is the delta's `stemlessExists`.
        if let Some(delta) = delta {
            let recorded = &paths_slice.cases[delta["pathsCase"].as_str().expect("pathsCase")];
            let mut stemless = Vec::new();
            if desktop != "none" {
                stemless.push(profile.fill(recorded["desktop"].as_str().expect("a desktop path")));
            }
            if menu == "present" {
                stemless.push(profile.fill(recorded["menu"].as_str().expect("a menu path")));
            }
            assert!(!stemless.is_empty(), "{id}: no stem-less path to offer");
            let spy = |path: &Path| stemless.iter().any(|p| same_path(platform, path, p));
            let got = shortcuts_exist_at(
                platform,
                &profile.paths,
                title,
                app_name,
                windows_desktop.as_deref(),
                &spy,
            );
            let want = delta["stemlessExists"].as_bool().expect("stemlessExists");
            if got != want {
                failures.push(format!("{id}: stem-less files answered {got} want {want}"));
            }
        }
    }
    assert!(
        failures.is_empty(),
        "exists mismatches:\n{}",
        failures.join("\n")
    );
    // A host that cannot make symlinks skips only the symlink cases; never most of the slice.
    assert!(
        replayed * 10 >= slice.cases.len() * 8,
        "only {replayed} of {} exists cases replayed",
        slice.cases.len()
    );
}

/// The `exists` deltas are exactly the cases whose non-empty title sanitizes to nothing (`sanitize_filename`
/// is pinned separately by `golden/sanitize`), each pointing at the `paths` golden that holds the TS's
/// stem-less paths for the same platform, title and registry answer.
#[test]
fn the_exists_deltas_are_exactly_the_cases_whose_title_sanitizes_to_nothing() {
    let slice = load("exists");
    let paths_slice = load("paths");
    let deltas = recorded_deltas("exists");
    let want: BTreeSet<&String> = slice
        .cases
        .iter()
        .filter(|(_, case)| {
            case["input"]["title"]
                .as_str()
                .is_some_and(|title| !title.is_empty() && sanitize_filename(title).is_empty())
        })
        .map(|(id, _)| id)
        .collect();
    assert!(
        !want.is_empty(),
        "no recorded exists case sanitizes to nothing"
    );
    assert_eq!(deltas.keys().collect::<BTreeSet<_>>(), want);
    for (id, delta) in &deltas {
        let reason = delta["reason"].as_str().unwrap_or_default();
        assert!(
            reason.starts_with(STEM_DELTA_REASON),
            "{id}: reason {reason:?}"
        );
        let app = delta["appName"].as_str().unwrap_or_default();
        assert!(!app.is_empty(), "{id}: an empty appName");
        assert_eq!(
            sanitize_filename(app),
            app,
            "{id}: appName is not a file name"
        );
        assert_eq!(delta["stemlessExists"], false, "{id}: stemlessExists");
        let paths_id = delta["pathsCase"].as_str().unwrap_or_default();
        let recorded = paths_slice
            .cases
            .get(paths_id)
            .unwrap_or_else(|| panic!("{id}: pathsCase {paths_id} is not a paths golden"));
        let case = &slice.cases[id];
        assert_eq!(recorded["platform"], case["platform"], "{id}: platform");
        assert_eq!(
            recorded["input"]["title"], case["input"]["title"],
            "{id}: title"
        );
        assert_eq!(
            recorded["windowsRegistry"].as_bool().unwrap_or(false),
            case["windowsRegistry"].as_bool().unwrap_or(false),
            "{id}: registry answer"
        );
        assert_eq!(
            recorded["sanitized"], "",
            "{id}: the paths case is stem-less"
        );
    }
}

const PROOF_DELTA_REASON: &str = "quick 261204-oyh:";

/// The proof deltas recorded beside the exists slice (`golden/exists/proof-deltas.json`, quick 261204-oyh):
/// case id to its reason and the answer the Rust gives on purpose.
fn proof_deltas() -> BTreeMap<String, Value> {
    let text = fs::read_to_string(golden_dir("exists").join("proof-deltas.json"))
        .unwrap_or_else(|e| panic!("exists/proof-deltas.json: {e}"));
    serde_json::from_str(&text)
        .unwrap_or_else(|e| panic!("exists/proof-deltas.json is not an object of cases: {e}"))
}

/// Writes `menu_file` the way GameLib writes it: the Linux `.desktop` writer, the macOS bundle writer, or on
/// Windows the UTF-16LE launch URL behind a `.lnk` header (the `.lnk` writer needs PowerShell).
fn write_gamelib_menu(
    profile: &Profile,
    platform: Platform,
    title: &str,
    app_name: &str,
    menu_file: &Path,
) {
    match platform {
        Platform::Linux => {
            fs::create_dir_all(menu_file.parent().expect("a menu parent")).expect("menu dir");
            write_desktop_file(menu_file, title, app_name, "legendary", None, None)
                .expect("GameLib's .desktop file");
        }
        Platform::Mac => {
            let written = write_mac_app(
                &profile.paths,
                title,
                app_name,
                "legendary",
                &profile.paths.shell_exe,
                None,
                &[],
            )
            .expect("GameLib's bundle");
            assert_eq!(written.bundle, menu_file, "the bundle is the menu path");
        }
        Platform::Windows => {
            fs::create_dir_all(menu_file.parent().expect("a menu parent")).expect("menu dir");
            let mut bytes = vec![0x4C, 0, 0, 0];
            bytes.extend(
                format!("GAMELIB-LNK \"gamelib://launch?appName={app_name}&runner=legendary\"")
                    .encode_utf16()
                    .flat_map(u16::to_le_bytes),
            );
            fs::write(menu_file, bytes).expect("GameLib's .lnk");
        }
    }
}

/// Arms 2 and 3 of the exists replay (quick 261204-oyh). Arm 2: every case, seeded exactly as arm 1 seeds
/// it, through the production `shortcuts_proven_at` with no spy (a spy cannot stand in for a GameLib item, and
/// the synthetic registry Desktop has nothing on disk) answers the delta's `exists` for a delta case and the
/// TS's answer otherwise. Arm 3: every delta case with a menu item, re-seeded with its Desktop item as
/// recorded and its menu item written as GameLib writes it, answers `true`.
#[tokio::test]
async fn exists_replays_the_proof_deltas_through_the_production_function() {
    let slice = load("exists");
    slice.assert_floor("exists");
    let stem = recorded_deltas("exists");
    let proof = proof_deltas();
    let mut failures = Vec::new();
    let (mut proven_replayed, mut owned_replayed, mut owned_wanted) = (0usize, 0usize, 0usize);
    for (id, case) in &slice.cases {
        let app_name = stem
            .get(id)
            .map_or(REPLAY_APP_NAME, |d| d["appName"].as_str().expect("appName"));
        let platform = platform_of(case["platform"].as_str().expect("platform"));
        let registry = case["windowsRegistry"].as_bool().unwrap_or(false);
        let title = case["input"]["title"].as_str();
        let desktop = case["input"]["desktop"].as_str().expect("desktop state");
        let menu = case["input"]["menu"].as_str().expect("menu state");
        let want = proof.get(id).map_or_else(
            || case["exists"].as_bool().expect("exists"),
            |delta| delta["exists"].as_bool().expect("a delta's exists"),
        );
        let windows_desktop = if platform == Platform::Windows {
            windows_desktop_dir(&reg_runner(registry), &[]).await
        } else {
            None
        };
        let answer = |profile: &Profile| {
            shortcuts_proven_at(
                platform,
                &profile.paths,
                title,
                app_name,
                windows_desktop.as_deref(),
            )
        };

        // Arm 2.
        let profile = Profile::new();
        let mut seeded = true;
        if let Some(title) = title.filter(|t| !t.is_empty()) {
            let (desktop_file, menu_file) = shortcut_files(
                platform,
                &profile.paths,
                title,
                app_name,
                windows_desktop.as_deref(),
            );
            let menu_file = menu_file.expect("every platform has a menu path");
            let case = ExistsCase {
                platform,
                registry,
                title,
                desktop,
                menu,
            };
            seeded = seed(&profile, &case, desktop_file.as_deref(), &menu_file);
        }
        if seeded {
            proven_replayed += 1;
            let got = answer(&profile);
            if got != want {
                failures.push(format!("{id}: proven {got} want {want}"));
            }
        }

        // Arm 3.
        if !(proof.contains_key(id) && menu == "present") {
            continue;
        }
        owned_wanted += 1;
        let title = title
            .filter(|t| !t.is_empty())
            .expect("a delta case has a title");
        let profile = Profile::new();
        let (desktop_file, menu_file) = shortcut_files(
            platform,
            &profile.paths,
            title,
            app_name,
            windows_desktop.as_deref(),
        );
        let menu_file = menu_file.expect("every platform has a menu path");
        write_gamelib_menu(&profile, platform, title, app_name, &menu_file);
        let case = ExistsCase {
            platform,
            registry,
            title,
            desktop,
            menu: "none",
        };
        if !seed(&profile, &case, desktop_file.as_deref(), &menu_file) {
            continue;
        }
        owned_replayed += 1;
        if !answer(&profile) {
            failures.push(format!("{id}: GameLib's own menu item answered false"));
        }
    }
    eprintln!(
        "exists proof replay: arm 2 replayed {proven_replayed} of {} cases; arm 3 replayed {owned_replayed} of {owned_wanted} delta cases with a menu item",
        slice.cases.len()
    );
    assert!(
        failures.is_empty(),
        "exists proof mismatches:\n{}",
        failures.join("\n")
    );
    assert!(
        proven_replayed * 10 >= slice.cases.len() * 8,
        "only {proven_replayed} of {} exists cases replayed through the proofs",
        slice.cases.len()
    );
    // Every delta case with a menu item is a GameLib write the host can make; only a Desktop symlink it
    // cannot make (a reported local skip, a panic on CI) leaves one out.
    assert!(
        owned_wanted > 0 && owned_replayed > 0,
        "no delta case with a menu item replayed ({owned_replayed} of {owned_wanted})"
    );
    let skippable = slice
        .cases
        .iter()
        .filter(|(id, case)| {
            proof.contains_key(*id)
                && case["input"]["menu"] == "present"
                && case["input"]["desktop"] == "symlink"
        })
        .count();
    assert!(
        owned_replayed + skippable >= owned_wanted,
        "arm 3 replayed {owned_replayed} of {owned_wanted}; only {skippable} could be a link skip"
    );
}

/// The proof deltas are exactly the cases whose recorded answer is `true`, except a macOS Desktop symlink (it
/// targets the bundle path, which the proof attributes to GameLib). The rule reads the goldens' own inputs,
/// never the code under test. Each entry answers `false` for one reason.
#[test]
fn the_exists_proof_deltas_are_exactly_the_true_cases_but_a_macos_desktop_link() {
    let slice = load("exists");
    let proof = proof_deltas();
    let want: BTreeSet<&String> = slice
        .cases
        .iter()
        .filter(|(_, case)| {
            case["exists"] == true
                && !(case["platform"] == "darwin" && case["input"]["desktop"] == "symlink")
        })
        .map(|(id, _)| id)
        .collect();
    assert!(!want.is_empty(), "no recorded exists case answers true");
    assert_eq!(proof.keys().collect::<BTreeSet<_>>(), want);
    for (id, delta) in &proof {
        let reason = delta["reason"].as_str().unwrap_or_default();
        assert!(
            reason.starts_with(PROOF_DELTA_REASON),
            "{id}: reason {reason:?}"
        );
        assert_eq!(delta["exists"], false, "{id}: exists");
    }
}

/// `reg.exe`'s answer for `Desktop`, in the format the parser reads.
fn reg_output(value: &str) -> String {
    format!(
        "\r\nHKEY_CURRENT_USER\\Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\User Shell Folders\r\n    Desktop    REG_SZ    {value}\r\n\r\n"
    )
}

/// The runner the exists oracle scripted: `reg.exe` answers the synthetic Desktop when the registry
/// answered, and exits non-zero when it did not.
fn reg_runner(registry: bool) -> ScriptedRunner {
    ScriptedRunner::answering(if registry {
        SpecOutput {
            code: Some(0),
            stdout: reg_output(REGISTRY_DESKTOP),
            ..SpecOutput::default()
        }
    } else {
        SpecOutput {
            code: Some(1),
            ..SpecOutput::default()
        }
    })
}

/// The scripted `reg.exe` a `windows/reg-*` golden recorded: `{code, stdout?, stderr?, timedOut?, throws?}`.
fn scripted_output(scripted: &Value) -> SpecOutput {
    if let Some(throws) = scripted["throws"].as_str() {
        // A spawn that could not start: no exit code, the reason in stderr (the SpecRunner contract).
        return SpecOutput {
            code: None,
            stderr: throws.to_string(),
            ..SpecOutput::default()
        };
    }
    SpecOutput {
        code: scripted["code"].as_i64().map(|c| c as i32),
        stdout: scripted["stdout"].as_str().unwrap_or_default().to_string(),
        stderr: scripted["stderr"].as_str().unwrap_or_default().to_string(),
        timed_out: scripted["timedOut"].as_bool().unwrap_or(false),
        ..SpecOutput::default()
    }
}

/// The recorded windows registry deltas (`golden/windows/deltas.json`): case id to the reason it differs.
fn windows_deltas() -> BTreeMap<String, String> {
    let text =
        fs::read_to_string(golden_dir("windows").join("deltas.json")).expect("windows deltas.json");
    serde_json::from_str(&text).expect("windows deltas.json is an object of strings")
}

/// The data of the first `REG_SZ` line of a recorded `reg.exe` stdout, found without the crate's parser:
/// the text after the four-space-delimited `REG_SZ` column, trailing whitespace trimmed.
fn recorded_reg_sz_data(stdout: &str) -> Option<String> {
    const COLUMN: &str = "    REG_SZ    ";
    stdout.split('\n').find_map(|piece| {
        let line = piece.strip_suffix('\r').unwrap_or(piece);
        line.find(COLUMN)
            .map(|at| line[at + COLUMN.len()..].trim_end().to_string())
    })
}

#[tokio::test]
async fn windows_registry_replays_every_reg_golden() {
    let slice = load("windows");
    slice.assert_floor("windows");
    let deltas = windows_deltas();
    let mut replayed = 0usize;
    let mut failures = Vec::new();
    // The delta set is gated without the code under test: every delta names a reg- case, and a reg- case
    // has a delta exactly when its recorded REG_SZ data holds a percent sign.
    for (id, reason) in &deltas {
        assert!(
            id.starts_with("reg-") && slice.cases.contains_key(id),
            "windows deltas.json names no reg- case: {id}"
        );
        assert!(
            reason.starts_with("quick 261128-810:"),
            "{id}: the delta reason does not start with its quick id"
        );
    }
    for (id, case) in slice.cases.iter().filter(|(id, _)| id.starts_with("reg-")) {
        replayed += 1;
        let folder = match case["input"]["name"].as_str() {
            Some("Desktop") => WindowsShellFolder::Desktop,
            Some("Personal") => WindowsShellFolder::Personal,
            other => panic!("{id}: an unknown value name {other:?}"),
        };
        let env: Vec<(String, String)> = case["input"]["env"]
            .as_object()
            .expect("env is an object")
            .iter()
            .map(|(k, v)| (k.clone(), v.as_str().expect("env value").to_string()))
            .collect();
        let runner = ScriptedRunner::answering(scripted_output(&case["input"]["scripted"]));
        let got = read_windows_shell_folder(&runner, folder, &env).await;
        let want = case["folder"].as_str().map(PathBuf::from);
        if got != want {
            failures.push(format!("{id}: folder {got:?} want {want:?}"));
        }
        // The spawn: one `reg.exe query` with the recorded argv, timeout and hidden window, no env change,
        // no cwd and no stdin.
        let spawns = runner.spawns();
        let recorded = &case["spawns"][0];
        let argv: Vec<String> = recorded["argv"]
            .as_array()
            .expect("argv")
            .iter()
            .map(|a| a.as_str().expect("argv entry").to_string())
            .collect();
        let timeout = recorded["options"]["timeoutMs"]
            .as_u64()
            .map(std::time::Duration::from_millis);
        let spawn_ok = spawns.len() == 1
            && case["spawns"].as_array().map(Vec::len) == Some(1)
            && spawns[0].program == recorded["program"].as_str().unwrap_or_default()
            && spawns[0].argv == argv
            && spawns[0].timeout == timeout
            && spawns[0].hide_window
                == recorded["options"]["windowsHide"]
                    .as_bool()
                    .unwrap_or(false)
            && spawns[0].hide_window
            && spawns[0].replace_env == recorded["options"]["replaceEnv"].as_bool().unwrap_or(true)
            && spawns[0].env.is_empty()
            && spawns[0].cwd.is_none()
            && spawns[0].stdin.is_none()
            && spawns[0].label == "shortcuts-reg";
        if !spawn_ok {
            failures.push(format!("{id}: spawn {:?} want {recorded}", spawns));
        }

        // The windows delta (quick 261128-810): a REG_SZ value is read literally, so a recorded REG_SZ whose
        // data holds a percent sign gets a second arm, its data plus `\10%`.
        let stdout = case["input"]["scripted"]["stdout"]
            .as_str()
            .unwrap_or_default();
        let sz_data = recorded_reg_sz_data(stdout);
        let wants_delta = sz_data.as_deref().is_some_and(|data| data.contains('%'));
        if wants_delta != deltas.contains_key(id) {
            failures.push(format!(
                "{id}: a recorded REG_SZ with a percent sign needs exactly one windows delta (REG_SZ percent {wants_delta}, delta {})",
                deltas.contains_key(id)
            ));
        }
        let (true, Some(data)) = (deltas.contains_key(id), sz_data) else {
            continue;
        };
        let needle = format!("REG_SZ    {data}");
        assert_eq!(
            stdout.matches(&needle).count(),
            1,
            "{id}: the REG_SZ data is not in the stdout exactly once"
        );
        // The arm must discriminate: its first `%...%` pair names a variable the case environment does not
        // set, so the recorded rule (expand REG_SZ) would have answered None.
        let arm_data = format!("{data}\\10%");
        let first = arm_data
            .find('%')
            .expect("the arm data holds a percent sign");
        let rest = &arm_data[first + 1..];
        let close = rest.find('%').expect("the arm data holds a %NAME% pair");
        let name = rest[..close].to_uppercase();
        assert!(
            !env.iter().any(|(k, _)| k.to_uppercase() == name),
            "{id}: the arm's variable {name:?} is set, so the arm proves nothing"
        );
        let arm_stdout = stdout.replacen(&needle, &format!("{needle}\\10%"), 1);
        let want = Some(PathBuf::from(format!(
            "{}\\10%",
            case["folder"].as_str().expect("the recorded folder")
        )));
        let mut scripted = scripted_output(&case["input"]["scripted"]);
        scripted.stdout = arm_stdout;
        let arm_runner = ScriptedRunner::answering(scripted);
        let got = read_windows_shell_folder(&arm_runner, folder, &env).await;
        if got != want {
            failures.push(format!("{id} (delta arm): folder {got:?} want {want:?}"));
        }
    }
    assert!(replayed >= 20, "only {replayed} reg goldens replayed");
    assert!(
        failures.is_empty(),
        "reg mismatches:\n{}",
        failures.join("\n")
    );
}
