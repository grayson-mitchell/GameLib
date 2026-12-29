//! Replays the 94-07 removal goldens through `shortcuts_remove` (94-18, D-22, D-29) and pins what the
//! TypeScript never did: a shortcut item is deleted only when GameLib provably wrote it.
//!
//! A golden is the TS's answer (everything under the shortcut paths removed, a user's own items
//! included). The Rust port refuses what it cannot prove, so each case that holds an item GameLib did not
//! write replays against its recorded D-29 delta in `deltas.json`: the item stays where it was and is
//! reported refused, and every other item is removed exactly as the TS removed it.
//!
//! The 3 `*-created-both-reserved-con` cases (quick 261129-cn1) replay against `stem-deltas.json`: a title
//! that sanitizes to nothing names its files by the app name, where the TS wrote a stem-less `.app`,
//! `.desktop` or `.lnk`. The case seeds the TS's tree with those names renamed `conapp.<ext>`
//! (`tests/common`), and the removal is compared against the TS's own `after`, empty.
//! `the_remove_stem_deltas_are_exactly_the_cases_whose_title_sanitizes_to_nothing` holds the set to the inputs.
//!
//! Quick 261204-nng replays the same 3 cases a second time UN-renamed: the TS's literal stem-less tree is
//! seeded, and removing it for its own game (`conapp`, `legendary`) through the legacy path ends in the
//! TS's own `after`, empty, while removing it for another app name or runner leaves it byte for byte. The
//! app-name plan finds nothing on that tree, so only the legacy removal can account for the empty `after`.
//!
//! Every case builds a fresh `FakeHome`. The Windows cases run through the same pure removal over a layout
//! of real temp folders (a Windows path is a backslash string, which a Unix host cannot walk); the
//! `.lnk` files the goldens record as marker text are seeded as UTF-16LE, which is how a real `.lnk`
//! carries its arguments (94-16 proved it against a real PowerShell run).
//!
//! A host that cannot make symlinks (a Windows account without the privilege) skips the cases that need
//! one and says so on stderr; on CI that is a panic, not a skip.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use gamelib_core::clock::SystemClock;
use gamelib_core::shutdown::Shutdown;
use gamelib_i18n::Catalog;
use gamelib_shortcuts::ctx::{Platform, ShortcutPaths, ShortcutsCtx, ShortcutsLog};
use gamelib_shortcuts::exists::{shortcut_path_present, shortcut_proven};
use gamelib_shortcuts::mac::{link_desktop, write_mac_app};
use gamelib_shortcuts::notice;
use gamelib_shortcuts::paths::shortcut_stem;
use gamelib_shortcuts::remove::{
    legacy_plan, plan, remove_legacy_files, remove_shortcut_files, Planned, Shortcut,
};
use gamelib_shortcuts::testing::RecordingUi;
use gamelib_store::host::StoreHost;
use gamelib_testutil::FakeHome;
use serde_json::{json, Value};

mod common;

fn golden_dir(slice: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("fixtures")
        .join("golden")
        .join(slice)
}

fn on_ci() -> bool {
    std::env::var_os("CI").is_some()
}

/// A path as a golden writes it: `/` separators, whatever the host.
fn portable(path: &str) -> String {
    path.replace('\\', "/")
}

/// Every case of the remove slice (not the manifest or either delta file) by id, held to its manifest: the directory matches the count and
/// clears the floor.
fn remove_cases() -> BTreeMap<String, Value> {
    let manifest: Value = serde_json::from_str(
        &fs::read_to_string(golden_dir("remove").join("MANIFEST.json")).expect("a manifest"),
    )
    .expect("MANIFEST.json is JSON");
    let count = manifest["count"].as_u64().expect("manifest count") as usize;
    let floor = manifest["floor"].as_u64().expect("manifest floor") as usize;
    let mut cases = BTreeMap::new();
    for entry in fs::read_dir(golden_dir("remove")).expect("the slice directory exists") {
        let path = entry.expect("a directory entry").path();
        let name = path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or_default();
        if !name.ends_with(".json")
            || name == "MANIFEST.json"
            || name == "deltas.json"
            || name == common::STEM_DELTAS
        {
            continue;
        }
        let text = fs::read_to_string(&path).expect("a golden is readable");
        let value: Value =
            serde_json::from_str(&text).unwrap_or_else(|e| panic!("remove/{name}: not JSON: {e}"));
        cases.insert(name.trim_end_matches(".json").to_string(), value);
    }
    assert_eq!(
        cases.len(),
        count,
        "remove: the directory holds {} goldens, the manifest says {count}",
        cases.len()
    );
    assert!(cases.len() >= floor, "remove: under the floor {floor}");
    cases
}

fn deltas() -> Value {
    serde_json::from_str(
        &fs::read_to_string(golden_dir("remove").join("deltas.json")).expect("deltas.json"),
    )
    .expect("deltas.json is JSON")
}

/// The oracle's profile layout, over a fresh `FakeHome`.
struct Profile {
    home: FakeHome,
    paths: ShortcutPaths,
}

impl Profile {
    fn new() -> Profile {
        let home = FakeHome::new("gamelib-shortcuts-remove-");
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

    /// The golden's placeholders, replaced by this profile's own paths.
    fn fill(&self, text: &str) -> String {
        text.replace("<SHELL_EXE>", &self.paths.shell_exe.to_string_lossy())
            .replace("<HOME>", &self.root().to_string_lossy())
    }
}

fn platform_of(case: &Value) -> Platform {
    match case["platform"].as_str().expect("a platform") {
        "darwin" => Platform::Mac,
        "linux" => Platform::Linux,
        "win32" => Platform::Windows,
        other => panic!("unknown platform {other}"),
    }
}

/// The bytes a seeded file holds: the golden's text, except a Windows `.lnk`, whose arguments a real
/// shell link stores as UTF-16LE.
fn seeded_bytes(profile: &Profile, path: &str, text: &str) -> Vec<u8> {
    let text = profile.fill(text);
    if path.ends_with(".lnk") {
        text.encode_utf16().flat_map(u16::to_le_bytes).collect()
    } else {
        text.into_bytes()
    }
}

/// Writes a golden `before` tree into the profile: files first, then links (a link to a directory needs
/// its target to exist on Windows). False when this host cannot make a link.
fn seed(profile: &Profile, entries: &[Value]) -> bool {
    let mut links = Vec::new();
    for entry in entries {
        let rel = entry["path"].as_str().expect("path");
        let path = profile.root().join(rel);
        fs::create_dir_all(path.parent().expect("a parent")).expect("parent dir");
        match entry["kind"].as_str().expect("kind") {
            "file" => fs::write(
                &path,
                seeded_bytes(profile, rel, entry["utf8"].as_str().unwrap_or("")),
            )
            .expect("seed file"),
            _ => links.push((
                path,
                PathBuf::from(profile.fill(entry["symlinkTarget"].as_str().expect("target"))),
            )),
        }
    }
    for (link, target) in links {
        #[cfg(unix)]
        let made = std::os::unix::fs::symlink(&target, &link);
        #[cfg(windows)]
        let made = if target.is_dir() {
            std::os::windows::fs::symlink_dir(&target, &link)
        } else {
            std::os::windows::fs::symlink_file(&target, &link)
        };
        if !gamelib_testutil::require_link(made, "a seeded Desktop symlink", on_ci()) {
            return false;
        }
    }
    true
}

/// One item of a tree: its bytes, or its link target.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Item {
    File(Vec<u8>),
    Link(String),
}

/// Every file and symlink under the profile root (never following a link), keyed by the path relative to
/// it.
fn snapshot(root: &Path) -> BTreeMap<String, Item> {
    fn walk(root: &Path, at: &Path, out: &mut BTreeMap<String, Item>) {
        let Ok(entries) = fs::read_dir(at) else {
            return;
        };
        for entry in entries {
            let path = entry.expect("a directory entry").path();
            let meta = fs::symlink_metadata(&path).expect("metadata");
            let key = portable(
                &path
                    .strip_prefix(root)
                    .expect("inside the root")
                    .to_string_lossy(),
            );
            if meta.file_type().is_symlink() {
                let target = fs::read_link(&path).expect("a link target");
                out.insert(key, Item::Link(portable(&target.to_string_lossy())));
            } else if meta.is_dir() {
                walk(root, &path, out);
            } else {
                out.insert(key, Item::File(fs::read(&path).expect("file bytes")));
            }
        }
    }
    let mut out = BTreeMap::new();
    walk(root, root, &mut out);
    out
}

/// What a golden tree says should be on disk, keyed by path.
fn expected_tree(profile: &Profile, entries: &[Value]) -> BTreeMap<String, Item> {
    entries
        .iter()
        .map(|entry| {
            let rel = entry["path"].as_str().expect("path");
            let item = match entry["kind"].as_str().expect("kind") {
                "file" => Item::File(seeded_bytes(
                    profile,
                    rel,
                    entry["utf8"].as_str().unwrap_or(""),
                )),
                _ => Item::Link(portable(
                    &profile.fill(entry["symlinkTarget"].as_str().expect("target")),
                )),
            };
            (portable(rel), item)
        })
        .collect()
}

fn entries(case: &Value, side: &str) -> Vec<Value> {
    case["tree"][side].as_array().cloned().unwrap_or_default()
}

/// Where the case's shortcut files are. Windows paths are backslash strings, so off Windows the layout is
/// built from real temp folders, the way the oracle's profile is laid out.
fn planned_for(platform: Platform, profile: &Profile, input: &Value) -> Planned {
    let title = input["title"].as_str().expect("title");
    let app_name = input["appName"].as_str().expect("appName");
    if platform != Platform::Windows {
        return plan(platform, &profile.paths, title, app_name, None);
    }
    let registry_desktop = input["registryDesktop"].as_bool().unwrap_or(false);
    windows_layout(profile, title, app_name, registry_desktop)
}

/// The Windows plan over real temp folders. Its file name follows the one rule the crate applies
/// ([`shortcut_stem`]: the title, else the app name), not a second copy of it.
fn windows_layout(
    profile: &Profile,
    title: &str,
    app_name: &str,
    registry_desktop: bool,
) -> Planned {
    let stem = shortcut_stem(title, app_name).expect("a file name");
    windows_layout_named(profile, &format!("{stem}.lnk"), registry_desktop)
}

/// The stem-less Windows pair the code before quick 261129-cn1 wrote, over the same real temp folders.
fn windows_legacy_layout(profile: &Profile, registry_desktop: bool) -> Planned {
    windows_layout_named(profile, ".lnk", registry_desktop)
}

fn windows_layout_named(profile: &Profile, name: &str, registry_desktop: bool) -> Planned {
    let desktop_root = profile.root().join("Desktop");
    let menu_root = profile
        .root()
        .join("AppData/Roaming/Microsoft/Windows/Start Menu/Programs");
    Planned {
        desktop: registry_desktop.then(|| Shortcut {
            path: desktop_root.join(name),
            trust_root: desktop_root.clone(),
        }),
        menu: Some(Shortcut {
            path: menu_root.join(name),
            trust_root: menu_root,
        }),
    }
}

/// The planned items the case says GameLib did not write (a hand-placed file, folder or link).
fn foreign_items<'a>(planned: &'a Planned, input: &Value) -> Vec<&'a Shortcut> {
    let mut out = Vec::new();
    if matches!(
        input["desktop"].as_str(),
        Some("file" | "folder" | "link-elsewhere" | "dangling-elsewhere")
    ) {
        out.extend(planned.desktop.as_ref());
    }
    if matches!(input["menu"].as_str(), Some("file" | "folder")) {
        out.extend(planned.menu.as_ref());
    }
    out
}

fn rel(profile: &Profile, item: &Shortcut) -> String {
    portable(
        &item
            .path
            .strip_prefix(profile.root())
            .expect("inside the profile")
            .to_string_lossy(),
    )
}

fn paths_of(items: &[PathBuf]) -> BTreeSet<PathBuf> {
    items.iter().cloned().collect()
}

/// Replays one removal case. `Ok(true)` when the host could not seed it and it was skipped.
fn replay(
    id: &str,
    case: &Value,
    deltas: &Value,
    stem: &BTreeMap<String, String>,
) -> Result<bool, String> {
    // A stem case seeds and expects the TS's tree with its stem-less names written `<appName>.<ext>`.
    let case = &common::with_stem_delta(id, case, stem);
    let profile = Profile::new();
    let platform = platform_of(case);
    let before = entries(case, "before");
    if !seed(&profile, &before) {
        return Ok(true);
    }
    let planned = planned_for(platform, &profile, &case["input"]);
    let foreign = foreign_items(&planned, &case["input"]);
    let foreign_present: BTreeSet<PathBuf> = foreign
        .iter()
        .filter(|item| fs::symlink_metadata(&item.path).is_ok())
        .map(|item| item.path.clone())
        .collect();
    let has_delta = deltas.get(id).is_some();
    if has_delta != !foreign_present.is_empty() {
        return Err(format!(
            "{id}: the delta ({has_delta}) and the items GameLib did not write ({}) disagree",
            foreign_present.len()
        ));
    }

    let outcome = remove_shortcut_files(platform, &planned, &[]);

    // The TS's `after`, except that an item the proof refuses stays exactly as it was before.
    let mut expected = expected_tree(&profile, &entries(case, "after"));
    let kept: Vec<String> = foreign
        .iter()
        .filter(|item| foreign_present.contains(&item.path))
        .map(|item| rel(&profile, item))
        .collect();
    for (path, item) in expected_tree(&profile, &before) {
        if kept
            .iter()
            .any(|k| path == *k || path.starts_with(&format!("{k}/")))
        {
            expected.insert(path, item);
        }
    }
    let actual = snapshot(profile.root());
    let mut problems = Vec::new();
    if actual != expected {
        problems.push(format!(
            "tree differs\n    got      {:?}\n    expected {:?}",
            actual.keys().collect::<Vec<_>>(),
            expected.keys().collect::<Vec<_>>()
        ));
        for key in actual.keys().chain(expected.keys()) {
            if actual.get(key) != expected.get(key) {
                problems.push(format!(
                    "    {key}: {:?} vs {:?}",
                    actual.get(key),
                    expected.get(key)
                ));
            }
        }
    }
    if paths_of(&outcome.refused) != foreign_present {
        problems.push(format!(
            "refused {:?}, expected exactly the items GameLib did not write {foreign_present:?}",
            outcome.refused
        ));
    }
    // What the TS removed and GameLib wrote is reported removed, once each.
    let removed = paths_of(&outcome.removed);
    if removed.len() != outcome.removed.len() || removed.iter().any(|p| foreign_present.contains(p))
    {
        problems.push(format!("removed {:?}", outcome.removed));
    }
    // A raw disk check (the TS's bare presence test): something is still there exactly when an item was
    // refused.
    let still_there = [&planned.desktop, &planned.menu]
        .into_iter()
        .flatten()
        .any(|item| shortcut_path_present(&item.path));
    if still_there != !foreign_present.is_empty() {
        problems.push(format!("something remains: {still_there}"));
    }
    // Quick 261204-oyh: whatever remains is not GameLib's. No planned item is proven after the removal, so
    // the renderer's `existsAfter` is false whatever was refused.
    let bundle = planned.menu.as_ref().map(|menu| menu.path.clone());
    let proven_left: Vec<PathBuf> = [(&planned.desktop, bundle), (&planned.menu, None)]
        .into_iter()
        .filter_map(|(item, link_target)| {
            let item = item.as_ref()?;
            shortcut_proven(platform, &item.path, link_target.as_deref()).then(|| item.path.clone())
        })
        .collect();
    if !proven_left.is_empty() {
        problems.push(format!("a GameLib shortcut remains: {proven_left:?}"));
    }
    if problems.is_empty() {
        Ok(false)
    } else {
        Err(format!("{id}:\n  {}", problems.join("\n  ")))
    }
}

#[test]
fn every_removal_golden_replays_with_its_recorded_delta() {
    let cases = remove_cases();
    let deltas = deltas();
    let stem = common::stem_deltas("remove");
    let (mut replayed, mut skipped, mut refusing, mut failures) = (0usize, 0usize, 0usize, vec![]);
    for (id, case) in &cases {
        // The `addclear-` goldens are the add side, replayed below as the same proof seen from removal.
        if id.starts_with("addclear-") {
            continue;
        }
        match replay(id, case, &deltas, &stem) {
            Ok(true) => skipped += 1,
            Ok(false) => {
                replayed += 1;
                refusing += usize::from(deltas.get(id.as_str()).is_some());
            }
            Err(problem) => failures.push(problem),
        }
    }
    println!("remove: {replayed} replayed ({refusing} against a D-29 delta), {skipped} skipped");
    assert!(
        failures.is_empty(),
        "removal mismatches:\n{}",
        failures.join("\n")
    );
    let add_side = cases
        .keys()
        .filter(|id| id.starts_with("addclear-"))
        .count();
    assert_eq!(replayed + skipped + add_side, cases.len());
    if !cfg!(windows) || on_ci() {
        assert_eq!(skipped, 0, "a link-capable host skips nothing");
    }
    // Every recorded D-29 delta belongs to a golden of this slice, and each removal case with one refuses.
    for id in deltas.as_object().expect("deltas is an object").keys() {
        assert!(cases.contains_key(id), "delta for an unknown case {id}");
    }
}

/// The stem deltas are the removal cases whose title sanitizes to nothing, and removing one empties the
/// tree the renamed TS case seeded: the proof still holds for the app-name files, which carry GameLib's marker.
#[test]
fn the_remove_stem_deltas_are_exactly_the_cases_whose_title_sanitizes_to_nothing() {
    let cases = remove_cases();
    let stem = common::stem_deltas("remove");
    common::assert_stem_delta_set("remove", &cases, &stem);
    for id in stem.keys() {
        let case = &cases[id];
        assert_eq!(
            entries(case, "after").len(),
            0,
            "{id}: the TS left something, so the stem case does not prove a full removal"
        );
        assert!(
            common::with_stem_delta(id, case, &stem) != *case,
            "{id}: the stem delta changed nothing"
        );
    }
}

#[test]
fn the_add_side_goldens_are_the_same_proof_seen_from_removal() {
    let cases = remove_cases();
    let deltas = deltas();
    let (mut kept, mut cleared) = (0usize, 0usize);
    for (id, case) in cases.iter().filter(|(id, _)| id.starts_with("addclear-")) {
        let profile = Profile::new();
        if !seed(&profile, &entries(case, "before")) {
            continue;
        }
        let planned = planned_for(Platform::Mac, &profile, &case["input"]);
        let before = snapshot(profile.root());
        let outcome = remove_shortcut_files(Platform::Mac, &planned, &[]);
        let after = snapshot(profile.root());
        if deltas.get(id.as_str()).is_some() {
            // A foreign Desktop item: left exactly as it was, and reported.
            assert_eq!(before, after, "{id}: an unproven item must not change");
            assert_eq!(outcome.refused.len(), 1, "{id}");
            assert!(outcome.removed.is_empty(), "{id}");
            kept += 1;
        } else {
            // GameLib's own legacy bundle, its stale link, or nothing: gone.
            assert!(after.is_empty(), "{id}: left {:?}", after.keys());
            assert!(outcome.refused.is_empty(), "{id}");
            cleared += 1;
        }
    }
    println!("add-side goldens through removal: {kept} kept, {cleared} cleared");
    if !cfg!(windows) || on_ci() {
        assert_eq!(kept + cleared, 7, "all seven addclear goldens");
    }
}

#[cfg(windows)]
#[test]
fn the_windows_plan_is_the_layout_the_replay_builds() {
    let profile = Profile::new();
    let desktop = profile.root().join("Desktop");
    for (title, app_name) in [("Plain Game", "plainapp"), ("CON", "conapp")] {
        let planned = plan(
            Platform::Windows,
            &profile.paths,
            title,
            app_name,
            Some(&desktop),
        );
        assert_eq!(planned, windows_layout(&profile, title, app_name, true));
        let no_registry = plan(Platform::Windows, &profile.paths, title, app_name, None);
        assert_eq!(
            no_registry,
            windows_layout(&profile, title, app_name, false)
        );
    }
}

// ---------------------------------------------------------------------------------------------------
// The op: arguments, outcome, notifications.

fn locales_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
        .join("..")
        .join("public")
        .join("locales")
}

fn ctx_for(profile: &Profile, platform: Platform) -> (ShortcutsCtx, Arc<RecordingUi>) {
    let ui = Arc::new(RecordingUi::default());
    let ctx = ShortcutsCtx::new(
        Arc::new(StoreHost::new()),
        Arc::new(SystemClock),
        platform,
        Shutdown::new(),
    )
    .with_paths(profile.paths.clone())
    .with_catalog(Arc::new(Catalog::load(&locales_dir(), "en")))
    .with_ui(ui.clone());
    (ctx, ui)
}

fn remove_args(title: &str, is_dlc: bool, notify: bool) -> Value {
    json!({
        "game": {
            "appName": "plainapp", "runner": "legendary", "title": title, "isDlc": is_dlc,
            "canAddSteamShortcut": true
        },
        "notify": notify
    })
}

async fn run(ctx: &ShortcutsCtx, args: Value) -> Value {
    gamelib_shortcuts::dispatch("shortcuts_remove", &[args], ctx)
        .await
        .expect("the op answers")
}

fn strings(value: &Value) -> BTreeSet<String> {
    value
        .as_array()
        .expect("an array")
        .iter()
        .map(|v| v.as_str().expect("a string").to_string())
        .collect()
}

/// A GameLib bundle and its Desktop link, written by the real writers. `None` when this host cannot make
/// the link (and this is not CI).
fn gamelib_bundle_and_link(profile: &Profile, title: &str, with_link: bool) -> Option<Planned> {
    let planned = plan(Platform::Mac, &profile.paths, title, "plainapp", None);
    write_mac_app(
        &profile.paths,
        title,
        "plainapp",
        "legendary",
        &profile.paths.shell_exe,
        None,
        &[],
    )
    .expect("the bundle is written");
    if with_link {
        let desktop = planned.desktop.as_ref().expect("desktop");
        let menu = planned.menu.as_ref().expect("menu");
        match link_desktop(&profile.paths, &desktop.path, &menu.path, &[]) {
            Ok(()) => {}
            Err(refused) => {
                assert!(!on_ci(), "cannot create a Desktop symlink on CI: {refused}");
                eprintln!("SKIPPED: cannot create a Desktop symlink locally: {refused}");
                return None;
            }
        }
    }
    Some(planned)
}

#[tokio::test]
async fn a_users_own_same_named_app_survives_and_is_refused() {
    let profile = Profile::new();
    let (ctx, ui) = ctx_for(&profile, Platform::Mac);
    let foo = profile.root().join("Applications").join("Foo.app");
    fs::create_dir_all(foo.join("Contents").join("MacOS")).expect("dirs");
    fs::write(
        foo.join("Contents").join("MacOS").join("run.sh"),
        "#!/bin/bash\necho the user's own launcher\n",
    )
    .expect("run.sh");
    fs::write(foo.join("Contents").join("Info.plist"), "<plist/>\n").expect("plist");

    let out = run(&ctx, remove_args("Foo", false, true)).await;

    assert!(foo.join("Contents").join("MacOS").join("run.sh").exists());
    assert_eq!(
        strings(&out["refused"]),
        BTreeSet::from([foo.to_string_lossy().into_owned()])
    );
    assert_eq!(out["removed"], json!([]));
    // Quick 261204-oyh: the user's own app is not a GameLib shortcut, so none remains and the notice is the
    // success one; `refused` still names what was left in place.
    assert_eq!(out["existsAfter"], json!(false));
    assert_eq!(
        ui.notices(),
        vec![(
            "Shortcuts".to_string(),
            notice::REMOVED_MAC.default.to_string()
        )]
    );
}

#[tokio::test]
async fn a_proven_bundle_and_its_desktop_link_are_removed_and_the_notice_names_the_desktop() {
    let profile = Profile::new();
    let (ctx, ui) = ctx_for(&profile, Platform::Mac);
    let Some(planned) = gamelib_bundle_and_link(&profile, "Plain Game", true) else {
        return;
    };
    let (desktop, menu) = (
        planned.desktop.expect("desktop").path,
        planned.menu.expect("menu").path,
    );

    let out = run(&ctx, remove_args("Plain Game", false, true)).await;

    assert!(fs::symlink_metadata(&desktop).is_err() && !menu.exists());
    assert_eq!(
        strings(&out["removed"]),
        BTreeSet::from([
            desktop.to_string_lossy().into_owned(),
            menu.to_string_lossy().into_owned()
        ])
    );
    assert_eq!(out["refused"], json!([]));
    assert_eq!(out["existsAfter"], json!(false));
    assert_eq!(
        ui.notices(),
        vec![(
            "Shortcuts".to_string(),
            notice::REMOVED_MAC_DESKTOP.default.to_string()
        )]
    );
}

#[tokio::test]
async fn without_a_desktop_item_the_notice_names_only_the_applications_folder() {
    let profile = Profile::new();
    let (ctx, ui) = ctx_for(&profile, Platform::Mac);
    gamelib_bundle_and_link(&profile, "Plain Game", false).expect("no link needed");

    let out = run(&ctx, remove_args("Plain Game", false, true)).await;

    assert_eq!(out["existsAfter"], json!(false));
    assert_eq!(
        ui.notices(),
        vec![(
            "Shortcuts".to_string(),
            notice::REMOVED_MAC.default.to_string()
        )]
    );
}

/// Quick 261204-oyh: a foreign Desktop item beside a GameLib bundle is left in place and refused, yet no
/// GameLib shortcut remains, so `existsAfter` is false and the notice is the success one. It names only the
/// Applications folder: the Desktop wording counts a Desktop item GameLib wrote, and this one was not.
#[tokio::test]
async fn a_foreign_desktop_item_beside_a_gamelib_bundle_is_kept_and_the_notice_names_only_applications(
) {
    let profile = Profile::new();
    let (ctx, ui) = ctx_for(&profile, Platform::Mac);
    let planned = gamelib_bundle_and_link(&profile, "Plain Game", false).expect("no link needed");
    let (desktop, menu) = (
        planned.desktop.expect("desktop").path,
        planned.menu.expect("menu").path,
    );
    fs::create_dir_all(desktop.parent().expect("a parent")).expect("Desktop");
    fs::write(&desktop, "the user's own file\n").expect("a foreign Desktop item");

    let out = run(&ctx, remove_args("Plain Game", false, true)).await;

    assert!(desktop.exists(), "the foreign Desktop item is kept");
    assert!(!menu.exists(), "the GameLib bundle is removed");
    assert_eq!(
        strings(&out["refused"]),
        BTreeSet::from([desktop.to_string_lossy().into_owned()])
    );
    assert_eq!(
        strings(&out["removed"]),
        BTreeSet::from([menu.to_string_lossy().into_owned()])
    );
    assert_eq!(out["existsAfter"], json!(false));
    assert_eq!(
        ui.notices(),
        vec![(
            "Shortcuts".to_string(),
            notice::REMOVED_MAC.default.to_string()
        )]
    );
}

#[tokio::test]
async fn the_store_manager_path_removes_and_says_nothing() {
    let profile = Profile::new();
    let (ctx, ui) = ctx_for(&profile, Platform::Mac);
    gamelib_bundle_and_link(&profile, "Plain Game", false).expect("no link needed");

    let out = run(&ctx, remove_args("Plain Game", false, false)).await;

    assert_eq!(out["removed"].as_array().map(Vec::len), Some(1));
    assert!(ui.notices().is_empty());
}

#[tokio::test]
async fn a_dlc_and_a_game_without_a_title_touch_nothing() {
    let profile = Profile::new();
    let (ctx, ui) = ctx_for(&profile, Platform::Mac);
    let planned = gamelib_bundle_and_link(&profile, "Plain Game", false).expect("no link needed");
    let menu = planned.menu.expect("menu").path;

    let dlc = run(&ctx, remove_args("Plain Game", true, true)).await;
    assert!(menu.exists(), "a DLC has no shortcut to remove");
    assert_eq!(dlc["removed"], json!([]));
    // The disk re-check still reports what is there.
    assert_eq!(dlc["existsAfter"], json!(true));

    let untitled = run(&ctx, remove_args("", false, true)).await;
    assert!(menu.exists());
    assert_eq!(untitled["existsAfter"], json!(false));
    assert_eq!(ui.notices().len(), 2);
}

#[test]
fn a_failed_delete_is_refused_not_swallowed() {
    // A proven bundle whose trust root is not its folder: the safety library refuses and nothing is deleted.
    let profile = Profile::new();
    let planned = gamelib_bundle_and_link(&profile, "Plain Game", false).expect("no link needed");
    let menu = planned.menu.expect("menu");
    let wrong_root = Planned {
        desktop: None,
        menu: Some(Shortcut {
            path: menu.path.clone(),
            trust_root: profile.root().join("Elsewhere"),
        }),
    };
    let outcome = remove_shortcut_files(Platform::Mac, &wrong_root, &[]);
    assert!(menu.path.exists());
    assert_eq!(outcome.refused, vec![menu.path]);
    assert!(outcome.removed.is_empty());
}

/// The op reads the stored settings itself: a proven bundle that holds `defaultInstallPath` or `sharedWinePrefix`
/// stays and is reported, and goes once neither setting names a folder in it.
#[tokio::test]
async fn a_proven_bundle_holding_a_stored_protected_folder_is_refused() {
    for setting in ["defaultInstallPath", "sharedWinePrefix"] {
        let profile = Profile::new();
        let planned =
            gamelib_bundle_and_link(&profile, "Plain Game", false).expect("no link needed");
        let menu = planned.menu.expect("menu").path;
        let inside = menu.join("Games");
        fs::create_dir_all(&inside).expect("a folder in the bundle");
        let run_with = |stored: PathBuf| {
            let app_folder = profile.root().join(".config").join("GameLib");
            fs::create_dir_all(&app_folder).expect("the app folder");
            let settings = json!({ "defaultSettings": { setting: stored.to_string_lossy() } });
            fs::write(app_folder.join("config.json"), settings.to_string()).expect("config.json");
            let (ctx, _) = ctx_for(&profile, Platform::Mac);
            ctx.with_user_data(app_folder)
        };

        let ctx = run_with(inside.clone());
        let outcome = run(&ctx, remove_args("Plain Game", false, false)).await;
        assert!(inside.exists(), "{setting}");
        assert_eq!(
            strings(&outcome["refused"]),
            BTreeSet::from([menu.to_string_lossy().into_owned()]),
            "{setting}"
        );

        let ctx = run_with(profile.root().join("Elsewhere"));
        let outcome = run(&ctx, remove_args("Plain Game", false, false)).await;
        assert!(!menu.exists(), "{setting}");
        assert_eq!(strings(&outcome["removed"]).len(), 1, "{setting}");
    }
}

/// The stem-less path of before quick 261129-cn1 asks the same list.
#[test]
fn a_proven_legacy_bundle_holding_a_protected_root_is_refused() {
    let profile = Profile::new();
    let planned = gamelib_bundle_and_link(&profile, "Plain Game", false).expect("no link needed");
    let inside = planned.menu.as_ref().expect("menu").path.join("Games");
    fs::create_dir_all(&inside).expect("a folder in the bundle");
    let protected = [inside.to_string_lossy().into_owned()];
    let kept = remove_legacy_files(Platform::Mac, &planned, "plainapp", "legendary", &protected);
    assert!(inside.exists() && kept.removed.is_empty());
    assert_eq!(kept.refused.len(), 1);
    let gone = remove_legacy_files(Platform::Mac, &planned, "plainapp", "legendary", &[]);
    assert!(!inside.exists());
    assert_eq!(gone.removed.len(), 1);
}

#[tokio::test]
async fn bad_arguments_answer_a_fixed_literal() {
    let profile = Profile::new();
    let (ctx, _) = ctx_for(&profile, Platform::Mac);
    let want = Err("shortcuts_remove:bad-args".to_string());
    let call = |args: Vec<Value>| {
        let ctx = &ctx;
        async move { gamelib_shortcuts::dispatch("shortcuts_remove", &args, ctx).await }
    };
    assert_eq!(call(vec![]).await, want);
    // `notify` is required: a caller that forgets it does not silently get a quiet or a loud op.
    let mut no_notify = remove_args("T", false, true);
    no_notify.as_object_mut().expect("object").remove("notify");
    assert_eq!(call(vec![no_notify]).await, want);
    let mut extra = remove_args("T", false, true);
    extra["secret-text"] = json!("x");
    assert_eq!(call(vec![extra]).await, want);
}

#[test]
fn every_notice_resolves_in_the_shipped_english_catalog_to_the_ts_default() {
    let catalog = Catalog::load(&locales_dir(), "en");
    for text in [
        notice::TITLE,
        notice::ADDED,
        notice::ADDED_MAC,
        notice::ADDED_MAC_DESKTOP,
        notice::ADD_FAILED,
        notice::REMOVED,
        notice::REMOVED_MAC,
        notice::REMOVED_MAC_DESKTOP,
        notice::REMOVE_FAILED,
    ] {
        let got = catalog.t(text.key, "MISSING-FROM-CATALOG", &serde_json::Map::new());
        assert_eq!(got, text.default, "{}", text.key);
    }
}

#[tokio::test]
async fn linux_removes_its_two_files_keeps_a_foreign_one_and_says_which() {
    use gamelib_shortcuts::linux::write_desktop_file;
    let profile = Profile::new();
    let (ctx, ui) = ctx_for(&profile, Platform::Linux);
    let planned = plan(
        Platform::Linux,
        &profile.paths,
        "Plain Game",
        "plainapp",
        None,
    );
    let (desktop, menu) = (
        planned.desktop.expect("desktop").path,
        planned.menu.expect("menu").path,
    );
    fs::create_dir_all(desktop.parent().expect("a parent")).expect("desktop dir");
    fs::create_dir_all(menu.parent().expect("a parent")).expect("menu dir");
    write_desktop_file(&desktop, "Plain Game", "plainapp", "legendary", None, None)
        .expect("desktop");
    write_desktop_file(&menu, "Plain Game", "plainapp", "legendary", None, None).expect("menu");

    let out = run(&ctx, remove_args("Plain Game", false, true)).await;
    assert!(!desktop.exists() && !menu.exists());
    assert_eq!(out["existsAfter"], json!(false));
    assert_eq!(
        ui.notices(),
        vec![("Shortcuts".to_string(), notice::REMOVED.default.to_string())]
    );

    // A user's own launcher of the same name is left alone and refused. It is not a GameLib shortcut, so
    // none remains and the notice is the success one (quick 261204-oyh).
    fs::write(&menu, "[Desktop Entry]\nName=Mine\nExec=/usr/bin/mine\n").expect("foreign");
    let out = run(&ctx, remove_args("Plain Game", false, true)).await;
    assert!(menu.exists());
    assert_eq!(
        strings(&out["refused"]),
        BTreeSet::from([menu.to_string_lossy().into_owned()])
    );
    assert_eq!(out["existsAfter"], json!(false));
    assert_eq!(ui.notices().len(), 2);
    assert_eq!(ui.notices()[1].1, notice::REMOVED.default);
}

#[cfg(windows)]
#[tokio::test]
async fn windows_reads_the_registry_desktop_and_removes_only_proven_lnk_files() {
    use gamelib_core::process::SpecOutput;
    use gamelib_shortcuts::testing::ScriptedRunner;
    let profile = Profile::new();
    let desktop_dir = profile.root().join("Desktop");
    let answer = format!(
        "\r\nHKEY_CURRENT_USER\\Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\User Shell Folders\r\n    Desktop    REG_SZ    {}\r\n\r\n",
        desktop_dir.display()
    );
    let runner = Arc::new(ScriptedRunner::answering(SpecOutput {
        code: Some(0),
        stdout: answer,
        ..SpecOutput::default()
    }));
    let (ctx, ui) = ctx_for(&profile, Platform::Windows);
    let ctx = ctx.with_proc(runner.clone());
    let planned = plan(
        Platform::Windows,
        &profile.paths,
        "Plain Game",
        "plainapp",
        Some(&desktop_dir),
    );
    let (desktop, menu) = (
        planned.desktop.expect("desktop").path,
        planned.menu.expect("menu").path,
    );
    for (path, text) in [
        (
            &desktop,
            "GAMELIB-LNK \"gamelib://launch?appName=plainapp&runner=legendary\"",
        ),
        (&menu, "FOREIGN-LNK C:\\Program Files\\Foreign\\foreign.exe"),
    ] {
        fs::create_dir_all(path.parent().expect("a parent")).expect("dir");
        fs::write(
            path,
            text.encode_utf16()
                .flat_map(u16::to_le_bytes)
                .collect::<Vec<u8>>(),
        )
        .expect("lnk");
    }

    let out = run(&ctx, remove_args("Plain Game", false, true)).await;

    assert!(!desktop.exists(), "the proven Desktop .lnk is removed");
    assert!(menu.exists(), "a user's own .lnk of the same name is not");
    assert_eq!(
        strings(&out["refused"]),
        BTreeSet::from([menu.to_string_lossy().into_owned()])
    );
    // Quick 261204-oyh: the user's own `.lnk` is not a GameLib shortcut, so none remains.
    assert_eq!(out["existsAfter"], json!(false));
    assert_eq!(runner.spawns().len(), 1, "one registry query");
    assert_eq!(ui.notices()[0].1, notice::REMOVED.default);
}

// ---------------------------------------------------------------------------------------------------
// Quick 261204-nng: the stem-less files the code before quick 261129-cn1 wrote for a title that sanitizes
// to nothing, removed only when the proof attributes them to THIS game (app name and runner).

fn remove_args_for(title: &str, app_name: &str, runner: &str, notify: bool) -> Value {
    json!({
        "game": {
            "appName": app_name, "runner": runner, "title": title, "isDlc": false,
            "canAddSteamShortcut": true
        },
        "notify": notify
    })
}

fn exist_args(app_name: &str, runner: &str, title: &str) -> Value {
    json!({ "appName": app_name, "runner": runner, "title": title })
}

/// The TS's own stem-less tree of a `*-created-both-reserved-con` golden, seeded un-renamed (no stem delta).
fn seed_stemless(profile: &Profile, id: &str) -> bool {
    seed(profile, &entries(&remove_cases()[id], "before"))
}

#[tokio::test]
async fn a_stemless_desktop_file_of_this_game_is_removed_and_never_counted_by_exists() {
    let profile = Profile::new();
    let (ctx, ui) = ctx_for(&profile, Platform::Linux);
    assert!(seed_stemless(&profile, "linux-created-both-reserved-con"));
    let desktop = profile.paths.linux_desktop().join(".desktop");
    let menu = profile
        .root()
        .join(".local/share/applications")
        .join(".desktop");
    assert!(desktop.exists() && menu.exists());

    // Only legacy files: the renderer never hears that a shortcut exists.
    let exists = gamelib_shortcuts::dispatch(
        "shortcuts_exist",
        &[exist_args("conapp", "legendary", "CON")],
        &ctx,
    )
    .await
    .expect("exists answers");
    assert_eq!(exists, json!(false));

    let out = run(&ctx, remove_args_for("CON", "conapp", "legendary", true)).await;

    assert!(
        snapshot(profile.root()).is_empty(),
        "both stem-less files are gone"
    );
    assert_eq!(out["removed"].as_array().map(Vec::len), Some(2));
    let removed: BTreeSet<String> = strings(&out["removed"])
        .into_iter()
        .map(|p| portable(&p))
        .collect();
    assert_eq!(
        removed,
        BTreeSet::from([
            portable(&desktop.to_string_lossy()),
            portable(&menu.to_string_lossy())
        ])
    );
    assert_eq!(out["refused"], json!([]));
    assert_eq!(out["existsAfter"], json!(false));
    assert_eq!(
        ui.notices(),
        vec![("Shortcuts".to_string(), notice::REMOVED.default.to_string())]
    );
}

#[tokio::test]
async fn a_stemless_desktop_file_of_another_game_is_left_and_not_refused() {
    for (app_name, runner) in [("otherapp", "legendary"), ("conapp", "gog")] {
        let profile = Profile::new();
        let (ctx, ui) = ctx_for(&profile, Platform::Linux);
        assert!(seed_stemless(&profile, "linux-created-both-reserved-con"));
        let before = snapshot(profile.root());

        let out = run(&ctx, remove_args_for("CON", app_name, runner, true)).await;

        assert_eq!(
            snapshot(profile.root()),
            before,
            "{app_name}/{runner}: another game's stem-less files stay byte-for-byte"
        );
        assert_eq!(out["removed"], json!([]), "{app_name}/{runner}");
        assert_eq!(out["refused"], json!([]), "{app_name}/{runner}");
        assert_eq!(out["existsAfter"], json!(false), "{app_name}/{runner}");
        // Not this game's shortcut, so not the failure notice.
        assert_eq!(
            ui.notices(),
            vec![("Shortcuts".to_string(), notice::REMOVED.default.to_string())],
            "{app_name}/{runner}"
        );
    }
}

#[tokio::test]
async fn a_title_that_survives_sanitizing_never_looks_at_the_stemless_path() {
    let profile = Profile::new();
    let (ctx, _) = ctx_for(&profile, Platform::Linux);
    let legacy = profile.paths.linux_desktop().join(".desktop");
    fs::create_dir_all(legacy.parent().expect("a parent")).expect("desktop dir");
    fs::write(
        &legacy,
        "[Desktop Entry]\nName=Plain Game\nExec=xdg-open gamelib://launch?appName=plainapp&runner=legendary\nTerminal=false\nType=Application\nCategories=Game;\n",
    )
    .expect("legacy");
    let before = snapshot(profile.root());

    let out = run(
        &ctx,
        remove_args_for("Plain Game", "plainapp", "legendary", true),
    )
    .await;

    assert_eq!(snapshot(profile.root()), before);
    assert_eq!(out["removed"], json!([]));
    assert_eq!(out["refused"], json!([]));
}

#[tokio::test]
async fn the_app_name_file_and_the_legacy_pair_are_removed_together() {
    use gamelib_shortcuts::linux::write_desktop_file;
    let profile = Profile::new();
    let (ctx, _) = ctx_for(&profile, Platform::Linux);
    assert!(seed_stemless(&profile, "linux-created-both-reserved-con"));
    let named = plan(Platform::Linux, &profile.paths, "CON", "conapp", None)
        .desktop
        .expect("desktop")
        .path;
    write_desktop_file(&named, "CON", "conapp", "legendary", None, None).expect("named");
    assert_eq!(snapshot(profile.root()).len(), 3);

    let out = run(&ctx, remove_args_for("CON", "conapp", "legendary", true)).await;

    assert!(snapshot(profile.root()).is_empty());
    assert_eq!(out["removed"].as_array().map(Vec::len), Some(3));
    assert!(strings(&out["removed"]).contains(&named.to_string_lossy().into_owned()));
    assert_eq!(out["refused"], json!([]));
    assert_eq!(out["existsAfter"], json!(false));
}

/// The legacy stem-less plan of a case: [`legacy_plan`] off Windows, the stem-less layout over real temp
/// folders on Windows (a Windows path is a backslash string a Unix host cannot walk).
fn legacy_planned_for(platform: Platform, profile: &Profile, input: &Value) -> Planned {
    let title = input["title"].as_str().expect("title");
    if platform != Platform::Windows {
        return legacy_plan(platform, &profile.paths, title, None);
    }
    windows_legacy_layout(profile, input["registryDesktop"].as_bool().unwrap_or(false))
}

fn present(planned: &Planned) -> BTreeSet<PathBuf> {
    [&planned.desktop, &planned.menu]
        .into_iter()
        .flatten()
        .filter(|item| fs::symlink_metadata(&item.path).is_ok())
        .map(|item| item.path.clone())
        .collect()
}

#[test]
fn the_reserved_con_goldens_remove_the_typescripts_stemless_tree_for_their_own_game() {
    let cases = remove_cases();
    let (mut replayed, mut skipped) = (0usize, 0usize);
    for id in common::stem_deltas("remove").keys() {
        let case = &cases[id];
        let profile = Profile::new();
        let platform = platform_of(case);
        if !seed(&profile, &entries(case, "before")) {
            eprintln!("SKIPPED: {id}: this host cannot make the seeded Desktop symlink");
            skipped += 1;
            continue;
        }
        // The app-name plan finds nothing on the TS's stem-less tree.
        let named = remove_shortcut_files(
            platform,
            &planned_for(platform, &profile, &case["input"]),
            &[],
        );
        assert!(
            named.removed.is_empty() && named.refused.is_empty(),
            "{id}: {named:?}"
        );
        let legacy = legacy_planned_for(platform, &profile, &case["input"]);
        let there = present(&legacy);
        assert_eq!(there.len(), 2, "{id}: both legacy items are seeded");

        let outcome = remove_legacy_files(platform, &legacy, "conapp", "legendary", &[]);

        assert_eq!(
            snapshot(profile.root()),
            expected_tree(&profile, &entries(case, "after")),
            "{id}: the TS's own after"
        );
        assert_eq!(paths_of(&outcome.removed), there, "{id}");
        assert!(
            outcome.refused.is_empty() && outcome.left.is_empty(),
            "{id}: {outcome:?}"
        );
        replayed += 1;
    }
    println!("reserved-con legacy replays: {replayed} replayed, {skipped} skipped");
    assert_eq!(replayed + skipped, 3);
    if !cfg!(windows) || on_ci() {
        assert_eq!(skipped, 0, "a link-capable host skips nothing");
    }
}

#[test]
fn a_stemless_tree_for_another_app_name_or_runner_is_left_byte_for_byte() {
    let cases = remove_cases();
    let (mut replayed, mut skipped) = (0usize, 0usize);
    for id in common::stem_deltas("remove").keys() {
        for (app_name, runner) in [("otherapp", "legendary"), ("conapp", "gog")] {
            let case = &cases[id];
            let profile = Profile::new();
            let platform = platform_of(case);
            if !seed(&profile, &entries(case, "before")) {
                eprintln!("SKIPPED: {id}: this host cannot make the seeded Desktop symlink");
                skipped += 1;
                continue;
            }
            let legacy = legacy_planned_for(platform, &profile, &case["input"]);
            let there = present(&legacy);
            let before = snapshot(profile.root());

            let outcome = remove_legacy_files(platform, &legacy, app_name, runner, &[]);

            assert_eq!(snapshot(profile.root()), before, "{id} {app_name}/{runner}");
            assert!(
                outcome.removed.is_empty() && outcome.refused.is_empty(),
                "{id} {app_name}/{runner}: {outcome:?}"
            );
            assert_eq!(paths_of(&outcome.left), there, "{id} {app_name}/{runner}");
            replayed += 1;
        }
    }
    println!("reserved-con negative arms: {replayed} replayed, {skipped} skipped");
    assert_eq!(replayed + skipped, 6);
    if !cfg!(windows) || on_ci() {
        assert_eq!(skipped, 0, "a link-capable host skips nothing");
    }
}

#[cfg(windows)]
#[test]
fn the_windows_legacy_plan_is_the_layout_the_replay_builds() {
    let profile = Profile::new();
    let desktop = profile.root().join("Desktop");
    assert_eq!(
        legacy_plan(Platform::Windows, &profile.paths, "CON", Some(&desktop)),
        windows_legacy_layout(&profile, true)
    );
    let no_registry = legacy_plan(Platform::Windows, &profile.paths, "CON", None);
    assert_eq!(no_registry, windows_legacy_layout(&profile, false));
    assert!(no_registry.desktop.is_none());
}

#[tokio::test]
async fn removing_a_stemless_mac_desktop_link_names_the_desktop_in_the_notice() {
    let profile = Profile::new();
    let (ctx, ui) = ctx_for(&profile, Platform::Mac);
    if !seed_stemless(&profile, "darwin-created-both-reserved-con") {
        eprintln!("SKIPPED: this host cannot make the seeded Desktop symlink");
        return;
    }

    let out = run(&ctx, remove_args_for("CON", "conapp", "legendary", true)).await;

    assert!(snapshot(profile.root()).is_empty(), "the TS's own after");
    assert_eq!(out["removed"].as_array().map(Vec::len), Some(2));
    assert_eq!(out["refused"], json!([]));
    assert_eq!(out["existsAfter"], json!(false));
    assert_eq!(
        ui.notices(),
        vec![(
            "Shortcuts".to_string(),
            notice::REMOVED_MAC_DESKTOP.default.to_string()
        )]
    );
}

/// The TS's stem-less bundle (`darwin-created-both-reserved-con`) written at `bundle` for `app_name`.
fn ts_bundle(profile: &Profile, bundle: &Path, app_name: &str) {
    let case = &remove_cases()["darwin-created-both-reserved-con"];
    for entry in entries(case, "before") {
        let rel = entry["path"].as_str().expect("path");
        let Some(inner) = rel.strip_prefix("Applications/.app/") else {
            continue;
        };
        let path = bundle.join(inner);
        fs::create_dir_all(path.parent().expect("a parent")).expect("dir");
        let text = profile
            .fill(entry["utf8"].as_str().expect("text"))
            .replace("appName=conapp", &format!("appName={app_name}"));
        fs::write(path, text).expect("bundle file");
    }
}

fn make_link(target: &Path, link: &Path) -> bool {
    fs::create_dir_all(link.parent().expect("a parent")).expect("dir");
    #[cfg(unix)]
    let made = std::os::unix::fs::symlink(target, link);
    #[cfg(windows)]
    let made = if target.is_dir() {
        std::os::windows::fs::symlink_dir(target, link)
    } else {
        std::os::windows::fs::symlink_file(target, link)
    };
    gamelib_testutil::require_link(made, "a stem-less Desktop symlink", on_ci())
}

#[test]
fn the_stemless_mac_desktop_item_is_this_games_only_through_its_own_bundle() {
    let mut skipped = 0usize;
    let layout = |profile: &Profile| {
        let legacy = legacy_plan(Platform::Mac, &profile.paths, "CON", None);
        let desktop = legacy.desktop.clone().expect("desktop").path;
        let bundle = legacy.menu.clone().expect("menu").path;
        (legacy, desktop, bundle)
    };

    // A link to the stem-less bundle while that bundle names another game: both stay.
    let profile = Profile::new();
    let (legacy, desktop, bundle) = layout(&profile);
    ts_bundle(&profile, &bundle, "otherapp");
    if make_link(&bundle, &desktop) {
        let before = snapshot(profile.root());
        let outcome = remove_legacy_files(Platform::Mac, &legacy, "conapp", "legendary", &[]);
        assert_eq!(snapshot(profile.root()), before);
        assert_eq!(
            paths_of(&outcome.left),
            BTreeSet::from([desktop.clone(), bundle.clone()])
        );
        assert!(outcome.removed.is_empty() && outcome.refused.is_empty());
    } else {
        skipped += 1;
    }

    // A dangling link to the stem-less bundle: attributable to nobody, so it stays.
    let profile = Profile::new();
    let (legacy, desktop, bundle) = layout(&profile);
    if make_link(&bundle, &desktop) {
        let before = snapshot(profile.root());
        let outcome = remove_legacy_files(Platform::Mac, &legacy, "conapp", "legendary", &[]);
        assert_eq!(snapshot(profile.root()), before);
        assert_eq!(outcome.left, vec![desktop.clone()]);
        assert!(outcome.removed.is_empty());
    } else {
        skipped += 1;
    }

    // A link elsewhere, even to a bundle that names this game: it stays.
    let profile = Profile::new();
    let (legacy, desktop, _) = layout(&profile);
    let elsewhere = profile.root().join("Elsewhere").join("G.app");
    ts_bundle(&profile, &elsewhere, "conapp");
    if make_link(&elsewhere, &desktop) {
        let before = snapshot(profile.root());
        let outcome = remove_legacy_files(Platform::Mac, &legacy, "conapp", "legendary", &[]);
        assert_eq!(snapshot(profile.root()), before);
        assert_eq!(outcome.left, vec![desktop.clone()]);
    } else {
        skipped += 1;
    }

    // A real stem-less Desktop bundle that names this game: removed.
    let profile = Profile::new();
    let (legacy, desktop, _) = layout(&profile);
    ts_bundle(&profile, &desktop, "conapp");
    let outcome = remove_legacy_files(Platform::Mac, &legacy, "conapp", "legendary", &[]);
    assert!(snapshot(profile.root()).is_empty());
    assert_eq!(outcome.removed, vec![desktop]);
    assert!(outcome.left.is_empty() && outcome.refused.is_empty());

    println!("stem-less mac Desktop items: {skipped} skipped");
    if !cfg!(windows) || on_ci() {
        assert_eq!(skipped, 0, "a link-capable host skips nothing");
    }
}

// ---------------------------------------------------------------------------------------------------
// G-100-11: the log tells a shortcut that is not GameLib's from one that would not delete.

#[derive(Default)]
struct Lines(Mutex<Vec<String>>);

impl Lines {
    fn all(&self) -> Vec<String> {
        self.0.lock().expect("the log").clone()
    }
}

impl ShortcutsLog for Lines {
    fn line(&self, text: &str) {
        self.0.lock().expect("the log").push(text.to_string());
    }
}

const UNPROVEN_LINE: &str =
    "shortcuts remove: an item was left in place, it is not provably a GameLib shortcut";

/// A folder that refuses an unlink (mode 0555) until dropped, so a failing test still cleans up.
#[cfg(unix)]
struct Locked(PathBuf);

#[cfg(unix)]
impl Locked {
    fn new(dir: &Path) -> Locked {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(dir, fs::Permissions::from_mode(0o555)).expect("lock the folder");
        Locked(dir.to_path_buf())
    }
}

#[cfg(unix)]
impl Drop for Locked {
    fn drop(&mut self) {
        use std::os::unix::fs::PermissionsExt;
        let _ = fs::set_permissions(&self.0, fs::Permissions::from_mode(0o755));
    }
}

#[cfg(unix)]
fn is_failed_delete_line(line: &str) -> bool {
    line.contains("could not be deleted") && !line.contains("not provably")
}

#[cfg(unix)]
#[tokio::test]
async fn a_proven_desktop_link_that_cannot_be_deleted_is_logged_as_a_failed_delete() {
    let profile = Profile::new();
    let (ctx, ui) = ctx_for(&profile, Platform::Mac);
    let lines = Arc::new(Lines::default());
    let ctx = ctx.with_log(lines.clone());
    let Some(planned) = gamelib_bundle_and_link(&profile, "Plain Game", true) else {
        return;
    };
    let (desktop, menu) = (
        planned.desktop.expect("desktop").path,
        planned.menu.expect("menu").path,
    );
    let _locked = Locked::new(desktop.parent().expect("a parent"));

    let out = run(&ctx, remove_args("Plain Game", false, true)).await;

    assert!(fs::symlink_metadata(&desktop).is_ok(), "the link is left");
    assert!(!menu.exists(), "the bundle is still removed");
    assert_eq!(
        strings(&out["refused"]),
        BTreeSet::from([desktop.to_string_lossy().into_owned()])
    );
    assert_eq!(out["existsAfter"], json!(true));
    assert_eq!(
        ui.notices(),
        vec![(
            "Shortcuts".to_string(),
            notice::REMOVE_FAILED.default.to_string()
        )]
    );
    let logged = lines.all();
    assert_eq!(logged.len(), 1, "{logged:?}");
    assert!(is_failed_delete_line(&logged[0]), "{logged:?}");
    assert!(
        logged[0].contains("System Settings → Privacy & Security → Files and Folders"),
        "{logged:?}"
    );
    assert!(!logged[0].contains("Plain Game"), "a line names no path");
}

#[cfg(unix)]
#[tokio::test]
async fn a_failed_delete_and_a_foreign_item_each_get_their_own_line() {
    let profile = Profile::new();
    let (ctx, _) = ctx_for(&profile, Platform::Mac);
    let lines = Arc::new(Lines::default());
    let ctx = ctx.with_log(lines.clone());
    let Some(planned) = gamelib_bundle_and_link(&profile, "Plain Game", true) else {
        return;
    };
    let (desktop, menu) = (
        planned.desktop.expect("desktop").path,
        planned.menu.expect("menu").path,
    );
    // The bundle is now the user's own: no GameLib marker.
    fs::write(
        menu.join("Contents").join("MacOS").join("run.sh"),
        "#!/bin/bash\necho the user's own launcher\n",
    )
    .expect("run.sh");
    let _locked = Locked::new(desktop.parent().expect("a parent"));

    let out = run(&ctx, remove_args("Plain Game", false, false)).await;

    assert_eq!(
        strings(&out["refused"]),
        BTreeSet::from([
            desktop.to_string_lossy().into_owned(),
            menu.to_string_lossy().into_owned()
        ])
    );
    let logged = lines.all();
    assert_eq!(logged.len(), 2, "{logged:?}");
    assert_eq!(logged[0], UNPROVEN_LINE);
    assert!(is_failed_delete_line(&logged[1]), "{logged:?}");
}

/// The stem-less files from before quick 261129-cn1 are deleted by the same rule, and a failure is logged
/// the same way. Off macOS the line names no System Settings pane.
#[cfg(unix)]
#[tokio::test]
async fn a_stemless_file_that_cannot_be_deleted_is_logged_as_a_failed_delete() {
    let profile = Profile::new();
    let (ctx, _) = ctx_for(&profile, Platform::Linux);
    let lines = Arc::new(Lines::default());
    let ctx = ctx.with_log(lines.clone());
    assert!(seed_stemless(&profile, "linux-created-both-reserved-con"));
    let desktop = profile.paths.linux_desktop().join(".desktop");
    let _locked = Locked::new(&profile.paths.linux_desktop());

    let out = run(&ctx, remove_args_for("CON", "conapp", "legendary", false)).await;

    assert!(desktop.exists());
    assert_eq!(
        strings(&out["refused"]),
        BTreeSet::from([desktop.to_string_lossy().into_owned()])
    );
    let logged = lines.all();
    assert_eq!(logged.len(), 1, "{logged:?}");
    assert!(is_failed_delete_line(&logged[0]), "{logged:?}");
    assert!(!logged[0].contains("Privacy"), "{logged:?}");
}

#[tokio::test]
async fn a_users_own_desktop_bundle_is_kept_uncounted_and_logged_as_unproven() {
    let profile = Profile::new();
    let (ctx, _) = ctx_for(&profile, Platform::Mac);
    let lines = Arc::new(Lines::default());
    let ctx = ctx.with_log(lines.clone());
    let own = profile.root().join("Desktop").join("Plain Game.app");
    let run_sh = own.join("Contents").join("MacOS").join("run.sh");
    fs::create_dir_all(run_sh.parent().expect("a parent")).expect("dirs");
    fs::write(&run_sh, "#!/bin/bash\necho the user's own launcher\n").expect("run.sh");

    let out = run(&ctx, remove_args("Plain Game", false, true)).await;

    assert!(run_sh.exists());
    assert_eq!(out["removed"], json!([]));
    assert_eq!(out["existsAfter"], json!(false));
    assert_eq!(lines.all(), vec![UNPROVEN_LINE.to_string()]);
}

#[tokio::test]
async fn nothing_on_disk_reports_and_logs_nothing() {
    let profile = Profile::new();
    let (ctx, _) = ctx_for(&profile, Platform::Mac);
    let lines = Arc::new(Lines::default());
    let ctx = ctx.with_log(lines.clone());

    let out = run(&ctx, remove_args("Plain Game", false, true)).await;

    assert_eq!(out["removed"], json!([]));
    assert_eq!(out["refused"], json!([]));
    assert_eq!(out["existsAfter"], json!(false));
    assert_eq!(lines.all(), Vec::<String>::new());
}
