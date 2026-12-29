//! Whether a shortcut for a game exists on disk right now (`shortcutsExists`), and the verdict removal
//! deletes by. Ported from `shortcutsExistOnDisk` in `sidecar/shortcutsFlowRegistration.ts` and
//! `shortcutPathPresent` in `shortcuts.ts`. Read-only: nothing here writes, deletes or creates.
//!
//! A shortcut is present when the creation proof removal uses ([`judge`], over [`crate::proof`])
//! attributes the item to GameLib (quick 261204-oyh). A same-named item GameLib did not write, or one
//! that cannot be read, is not a shortcut: Remove would refuse it (D-29), so reading it as present left
//! the switch on with no way to turn it off. Presence and removal agree by construction: an item reads
//! present exactly when `remove_shortcut_files` would delete it. A dangling macOS Desktop link still
//! counts when its target is exactly the bundle path (261026-ctm), because Remove deletes it.
//!
//! A game with no title is never looked up (260905-mv5): its title feeds a file path, and a made-up title
//! would produce a plausible path the app never wrote to. A title that sanitizes to nothing is looked up
//! under the game's app name, the name the writers gave its files (quick 261129-cn1); a stem-less file the
//! old code left is not this game's shortcut.
//!
//! Path selection and title gating are pinned to the TS by the `golden/exists` replay, which still drives
//! [`shortcuts_exist_at`] with the TS's bare presence test ([`shortcut_path_present`]); the answers the
//! proofs change are recorded in `golden/exists/proof-deltas.json`.

use std::fs;
use std::path::{Path, PathBuf};

use crate::ctx::{Platform, ShortcutPaths, ShortcutsCtx};
use crate::paths::shortcut_files;
use crate::proof::{
    is_gamelib_bundle, is_gamelib_desktop_file, is_gamelib_desktop_link, is_gamelib_lnk,
};
use crate::registry;

/// True when `path` exists or is a symlink, dangling or not. An empty path is never present.
///
/// This is the TypeScript's bare presence test, kept as the `golden/exists` replay's stand-in and for the
/// removal replay's raw disk check. No op answers from it any more (quick 261204-oyh): presence is
/// [`shortcut_proven`].
pub fn shortcut_path_present(path: &Path) -> bool {
    if path.exists() {
        return true;
    }
    std::fs::symlink_metadata(path).is_ok_and(|meta| meta.file_type().is_symlink())
}

/// Whether either shortcut file of `title` is present, with the presence test injected. `None` and
/// an empty title answer `false` without looking at the disk. `app_name` names the files when the title
/// sanitizes to nothing.
pub fn shortcuts_exist_at(
    platform: Platform,
    paths: &ShortcutPaths,
    title: Option<&str>,
    app_name: &str,
    windows_desktop: Option<&Path>,
    present: &dyn Fn(&Path) -> bool,
) -> bool {
    let Some(title) = title.filter(|t| !t.is_empty()) else {
        return false;
    };
    let (desktop, menu) = shortcut_files(platform, paths, title, app_name, windows_desktop);
    desktop.as_deref().is_some_and(present) || menu.as_deref().is_some_and(present)
}

/// What the proof says about one path.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Verdict {
    /// Nothing is there: nothing to remove, nothing to refuse.
    Absent,
    /// GameLib provably wrote it.
    Ours,
    /// Something is there that GameLib cannot attribute to itself, or that cannot be read.
    Unproven,
}

/// `bundle` is the Applications bundle a macOS Desktop link must point at to be GameLib's.
pub(crate) fn judge(platform: Platform, path: &Path, bundle: Option<&Path>) -> Verdict {
    let meta = match fs::symlink_metadata(path) {
        Ok(meta) => meta,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Verdict::Absent,
        Err(_) => return Verdict::Unproven,
    };
    let ours = match platform {
        Platform::Mac if meta.file_type().is_symlink() => {
            bundle.is_some_and(|bundle| is_gamelib_desktop_link(path, bundle))
        }
        Platform::Mac => is_gamelib_bundle(path),
        Platform::Linux => is_gamelib_desktop_file(path),
        Platform::Windows => is_gamelib_lnk(path),
    };
    if ours {
        Verdict::Ours
    } else {
        Verdict::Unproven
    }
}

/// Whether `path` holds a shortcut GameLib provably wrote: [`judge`] says [`Verdict::Ours`]. `bundle` is the
/// Applications bundle a macOS Desktop link must point at (`None` for the menu item itself).
pub fn shortcut_proven(platform: Platform, path: &Path, bundle: Option<&Path>) -> bool {
    judge(platform, path, bundle) == Verdict::Ours
}

/// Whether a shortcut GameLib provably wrote is on disk for `title` (quick 261204-oyh): [`shortcuts_exist_at`]
/// (the title gating and path selection `golden/exists` pins) with [`shortcut_proven`] as the presence test.
/// The Desktop path is judged with the menu path as its bundle and the menu path with none, the pairing
/// `remove_shortcut_files` uses, so an item reads present exactly when Remove would delete it.
pub fn shortcuts_proven_at(
    platform: Platform,
    paths: &ShortcutPaths,
    title: Option<&str>,
    app_name: &str,
    windows_desktop: Option<&Path>,
) -> bool {
    let Some(title) = title.filter(|t| !t.is_empty()) else {
        return false;
    };
    let (desktop, menu) = shortcut_files(platform, paths, title, app_name, windows_desktop);
    let proven = |path: &Path| {
        if desktop.as_deref() == Some(path) {
            shortcut_proven(platform, path, menu.as_deref())
        } else {
            shortcut_proven(platform, path, None)
        }
    };
    shortcuts_exist_at(
        platform,
        paths,
        Some(title),
        app_name,
        windows_desktop,
        &proven,
    )
}

/// The Windows Desktop folder, read from the registry (D-12): the native source first, then `reg.exe`;
/// `None` off Windows. On Windows no answer (no reader, a failed query, an absent or rejected value)
/// means there is no Desktop path, never a guessed one, and one line says why. The line carries a fixed
/// phrase only: the value holds the user's name (T-28-04).
pub(crate) async fn windows_desktop_for(ctx: &ShortcutsCtx) -> Option<PathBuf> {
    if ctx.platform != Platform::Windows {
        return None;
    }
    match registry::read_windows_shell_folder_from(
        ctx.shell_folders.as_deref(),
        ctx.proc.as_deref(),
        registry::WindowsShellFolder::Desktop,
        &ctx.expand_env,
    )
    .await
    {
        Ok(dir) => Some(dir),
        Err(miss) => {
            ctx.note(&format!(
                "shortcuts desktop: no Windows Desktop folder ({})",
                miss.reason()
            ));
            None
        }
    }
}

/// The `shortcuts_exist` op body: reads the Windows Desktop from the registry on Windows (D-12) and
/// answers whether a shortcut GameLib provably wrote is on disk ([`shortcuts_proven_at`]).
pub async fn shortcuts_exist(ctx: &ShortcutsCtx, app_name: &str, title: Option<&str>) -> bool {
    if title.is_none_or(str::is_empty) {
        ctx.note("shortcuts_exist: no title, shortcut lookup skipped");
        return false;
    }
    let windows_desktop = windows_desktop_for(ctx).await;
    shortcuts_proven_at(
        ctx.platform,
        &ctx.paths,
        title,
        app_name,
        windows_desktop.as_deref(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_empty_path_is_not_present() {
        assert!(!shortcut_path_present(Path::new("")));
    }

    #[test]
    fn a_missing_title_is_never_looked_up() {
        let paths = ShortcutPaths {
            user_home: PathBuf::from("/home/u"),
            ..ShortcutPaths::default()
        };
        let always = |_: &Path| true;
        assert!(!shortcuts_exist_at(
            Platform::Linux,
            &paths,
            None,
            "app",
            None,
            &always
        ));
        assert!(!shortcuts_exist_at(
            Platform::Linux,
            &paths,
            Some(""),
            "app",
            None,
            &always
        ));
        assert!(shortcuts_exist_at(
            Platform::Linux,
            &paths,
            Some("G"),
            "app",
            None,
            &always
        ));
    }

    #[test]
    fn a_title_that_sanitizes_to_nothing_is_looked_up_under_the_app_name_not_the_stemless_path() {
        let paths = ShortcutPaths {
            user_home: PathBuf::from("/home/u"),
            ..ShortcutPaths::default()
        };
        let only = |want: &'static str| move |p: &Path| p == Path::new(want);
        let at = |title: Option<&str>, present: &dyn Fn(&Path) -> bool| {
            shortcuts_exist_at(Platform::Linux, &paths, title, "conapp", None, present)
        };
        assert!(!at(Some("CON"), &only("/home/u/Desktop/.desktop")));
        assert!(!at(
            Some("CON"),
            &only("/home/u/.local/share/applications/.desktop")
        ));
        assert!(at(Some("CON"), &only("/home/u/Desktop/conapp.desktop")));
        assert!(at(
            Some("CON"),
            &only("/home/u/.local/share/applications/conapp.desktop")
        ));
        let always = |_: &Path| true;
        assert!(!at(None, &always) && !at(Some(""), &always));
    }

    use crate::testing::ScriptedRunner;
    use gamelib_core::clock::SystemClock;
    use gamelib_core::process::SpecOutput;
    use gamelib_core::shutdown::Shutdown;
    use gamelib_store::host::StoreHost;
    use gamelib_testutil::FakeHome;
    use std::sync::Arc;

    /// A Windows context whose Start Menu root is inside a fake home.
    fn windows_ctx(home: &FakeHome, proc: Option<Arc<ScriptedRunner>>) -> ShortcutsCtx {
        let app_data = home.root().join("AppData").join("Roaming");
        let mut ctx = ShortcutsCtx::new(
            Arc::new(StoreHost::new()),
            Arc::new(SystemClock),
            Platform::Windows,
            Shutdown::new(),
        )
        .with_paths(ShortcutPaths {
            user_home: home.root().to_path_buf(),
            app_data: Some(app_data),
            ..ShortcutPaths::default()
        });
        if let Some(proc) = proc {
            ctx = ctx.with_proc(proc);
        }
        ctx
    }

    fn reg_answer(value: &str) -> SpecOutput {
        SpecOutput {
            code: Some(0),
            stdout: format!(
                "\r\nHKEY_CURRENT_USER\\Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\User Shell Folders\r\n    Desktop    REG_SZ    {value}\r\n\r\n"
            ),
            ..SpecOutput::default()
        }
    }

    /// The UTF-16LE launch URL a GameLib `.lnk` carries in its arguments, which `is_gamelib_lnk` proves.
    fn gamelib_lnk_bytes() -> Vec<u8> {
        "GAMELIB-LNK \"gamelib://launch?appName=app&runner=legendary\""
            .encode_utf16()
            .flat_map(u16::to_le_bytes)
            .collect()
    }

    fn seed_start_menu_link(ctx: &ShortcutsCtx, title: &str) {
        let (_, menu) = shortcut_files(Platform::Windows, &ctx.paths, title, "app", None);
        let menu = menu.expect("a Windows Start Menu path");
        std::fs::create_dir_all(menu.parent().expect("a parent")).expect("menu dir");
        std::fs::write(menu, gamelib_lnk_bytes()).expect("menu link");
    }

    #[tokio::test]
    async fn windows_reads_the_desktop_through_one_hidden_bounded_reg_query() {
        let home = FakeHome::new("gamelib-shortcuts-exists-");
        let runner = Arc::new(ScriptedRunner::answering(reg_answer(
            "Z:\\GameLibOracle\\Desktop",
        )));
        let ctx = windows_ctx(&home, Some(Arc::clone(&runner)));
        seed_start_menu_link(&ctx, "Plain Game");
        assert!(shortcuts_exist(&ctx, "app", Some("Plain Game")).await);
        let spawns = runner.spawns();
        assert_eq!(spawns.len(), 1);
        assert_eq!(spawns[0].program, "reg.exe");
        assert!(spawns[0].hide_window, "reg.exe must not flash a console");
        assert_eq!(spawns[0].timeout, Some(crate::registry::REG_QUERY_TIMEOUT));
        assert_eq!(spawns[0].label, "shortcuts-reg");
    }

    #[tokio::test]
    async fn windows_without_a_runner_or_with_a_failed_query_has_no_desktop_path() {
        let home = FakeHome::new("gamelib-shortcuts-exists-");
        // No runner: the Start Menu link still counts, and nothing is spawned.
        let ctx = windows_ctx(&home, None);
        assert!(!shortcuts_exist(&ctx, "app", Some("Plain Game")).await);
        seed_start_menu_link(&ctx, "Plain Game");
        assert!(shortcuts_exist(&ctx, "app", Some("Plain Game")).await);
        // A failed query: no Desktop path, so a Desktop link cannot be found, only the menu one.
        let failed = Arc::new(ScriptedRunner::answering(SpecOutput {
            code: Some(1),
            ..SpecOutput::default()
        }));
        let ctx = windows_ctx(&home, Some(Arc::clone(&failed)));
        assert!(shortcuts_exist(&ctx, "app", Some("Plain Game")).await);
        assert_eq!(failed.spawns().len(), 1);
    }

    struct FixedSource(Option<registry::RegValue>);

    impl registry::ShellFolderSource for FixedSource {
        fn read(&self, _folder: registry::WindowsShellFolder) -> Option<registry::RegValue> {
            self.0.clone()
        }
    }

    #[derive(Default)]
    struct RecordingLog(std::sync::Mutex<Vec<String>>);

    impl crate::ctx::ShortcutsLog for RecordingLog {
        fn line(&self, text: &str) {
            if let Ok(mut lines) = self.0.lock() {
                lines.push(text.to_string());
            }
        }
    }

    impl RecordingLog {
        fn lines(&self) -> Vec<String> {
            self.0.lock().map(|l| l.clone()).unwrap_or_default()
        }
    }

    /// Windows only: the Desktop path is a real directory the link is seeded under, and a Windows path
    /// (drive letter, backslashes) is only a usable path on Windows.
    #[cfg(windows)]
    #[tokio::test]
    async fn a_native_source_finds_the_desktop_link_without_spawning() {
        let home = FakeHome::new("gamelib-shortcuts-exists-");
        let one_drive = home.root().join("OneDrive");
        let desktop = one_drive.join("デスクトップ");
        let runner = Arc::new(ScriptedRunner::answering(SpecOutput::default()));
        // The native answer carries a `.` segment, which normalises away.
        let raw = format!("{}\\.\\デスクトップ", one_drive.display());
        let source = FixedSource(Some(registry::RegValue {
            value_type: registry::RegValueType::Sz,
            data: raw,
        }));
        let ctx =
            windows_ctx(&home, Some(Arc::clone(&runner))).with_shell_folders(Arc::new(source));
        let (desktop_link, _) = shortcut_files(
            Platform::Windows,
            &ctx.paths,
            "Plain Game",
            "app",
            Some(&desktop),
        );
        let desktop_link = desktop_link.expect("a Desktop link path");
        std::fs::create_dir_all(desktop_link.parent().expect("a parent")).expect("desktop dir");
        std::fs::write(&desktop_link, gamelib_lnk_bytes()).expect("desktop link");
        assert!(shortcuts_exist(&ctx, "app", Some("Plain Game")).await);
        assert!(runner.spawns().is_empty());
    }

    #[tokio::test]
    async fn a_missing_desktop_writes_one_line_without_the_value() {
        let home = FakeHome::new("gamelib-shortcuts-exists-");
        let log = Arc::new(RecordingLog::default());
        let secret = "C:\\Users\\Zoë-Secret\\Desktop".to_string();
        // A relative answer is rejected; the line must name the reason and never the value.
        let ctx = windows_ctx(&home, None)
            .with_shell_folders(Arc::new(FixedSource(Some(registry::RegValue {
                value_type: registry::RegValueType::Sz,
                data: "Zoë-Secret".to_string(),
            }))))
            .with_log(Arc::clone(&log) as Arc<dyn crate::ctx::ShortcutsLog>);
        assert!(!shortcuts_exist(&ctx, "app", Some("Plain Game")).await);
        let lines = log.lines();
        assert_eq!(lines.len(), 1, "{lines:?}");
        assert!(lines[0].starts_with("shortcuts desktop: no Windows Desktop folder ("));
        assert!(!lines[0].contains("Zoë") && !lines[0].contains(&secret));
        // No source and no runner: still exactly one line, a different reason.
        let log = Arc::new(RecordingLog::default());
        let ctx = windows_ctx(&home, None)
            .with_log(Arc::clone(&log) as Arc<dyn crate::ctx::ShortcutsLog>);
        assert!(!shortcuts_exist(&ctx, "app", Some("Plain Game")).await);
        assert_eq!(log.lines().len(), 1);
    }

    // -----------------------------------------------------------------------------------------------
    // Quick 261204-oyh: a shortcut is present when the creation proof removal uses attributes it to
    // GameLib; a same-named item GameLib did not write is not one.

    fn proof_paths(home: &FakeHome) -> ShortcutPaths {
        ShortcutPaths {
            user_home: home.root().to_path_buf(),
            app_data: Some(home.root().join("AppData").join("Roaming")),
            shell_exe: PathBuf::from("/fake/GameLib"),
            ..ShortcutPaths::default()
        }
    }

    fn proven(platform: Platform, paths: &ShortcutPaths, desktop: Option<&Path>) -> bool {
        shortcuts_proven_at(platform, paths, Some("Plain Game"), "app", desktop)
    }

    fn write_at(path: &Path, bytes: &[u8]) {
        std::fs::create_dir_all(path.parent().expect("a parent")).expect("parent dir");
        std::fs::write(path, bytes).expect("seed");
    }

    fn utf16(text: &str) -> Vec<u8> {
        text.encode_utf16().flat_map(u16::to_le_bytes).collect()
    }

    /// Makes a link; false when this host cannot (a skip locally, a panic on CI).
    fn link(target: &Path, link: &Path) -> bool {
        std::fs::create_dir_all(link.parent().expect("a parent")).expect("link dir");
        #[cfg(unix)]
        let made = std::os::unix::fs::symlink(target, link);
        #[cfg(windows)]
        let made = if target.is_dir() {
            std::os::windows::fs::symlink_dir(target, link)
        } else {
            std::os::windows::fs::symlink_file(target, link)
        };
        gamelib_testutil::require_link(
            made,
            "a presence-proof symlink",
            std::env::var_os("CI").is_some(),
        )
    }

    #[test]
    fn linux_reads_only_a_desktop_file_gamelib_wrote() {
        let home = FakeHome::new("gamelib-shortcuts-proven-");
        let paths = proof_paths(&home);
        let (desktop, menu) = shortcut_files(Platform::Linux, &paths, "Plain Game", "app", None);
        let (desktop, menu) = (desktop.expect("desktop"), menu.expect("menu"));
        assert!(!proven(Platform::Linux, &paths, None), "nothing on disk");
        for foreign in [
            "[Desktop Entry]\nName=Plain Game\nExec=/usr/bin/their-launcher\n",
            "[Desktop Entry]\nName=Plain Game\nExec=xdg-open heroic://launch/legendary/app\n",
        ] {
            write_at(&menu, foreign.as_bytes());
            assert!(
                !proven(Platform::Linux, &paths, None),
                "a foreign .desktop is not GameLib's: {foreign}"
            );
            assert!(shortcut_path_present(&menu), "it is still on disk");
        }
        std::fs::remove_file(&menu).expect("clear");
        crate::linux::write_desktop_file(&menu, "Plain Game", "app", "legendary", None, None)
            .expect("GameLib's entry");
        assert!(proven(Platform::Linux, &paths, None));
        // A Desktop link to GameLib's own file is never a Linux shortcut.
        std::fs::remove_file(&menu).expect("clear");
        let target = home.root().join("elsewhere.desktop");
        crate::linux::write_desktop_file(&target, "Plain Game", "app", "legendary", None, None)
            .expect("a GameLib file elsewhere");
        if link(&target, &desktop) {
            assert!(
                !proven(Platform::Linux, &paths, None),
                "a link adds nothing"
            );
        }
    }

    #[test]
    fn windows_reads_only_a_lnk_carrying_the_gamelib_launch_url() {
        let home = FakeHome::new("gamelib-shortcuts-proven-");
        let paths = proof_paths(&home);
        let desktop_dir = home.root().join("Desktop");
        let (desktop, menu) = shortcut_files(
            Platform::Windows,
            &paths,
            "Plain Game",
            "app",
            Some(&desktop_dir),
        );
        let (desktop, menu) = (desktop.expect("desktop"), menu.expect("menu"));
        for foreign in [
            "FOREIGN-LNK C:\\Program Files\\Foreign\\foreign.exe",
            "HEROIC-LNK heroic://launch/?appName=app&runner=legendary",
        ] {
            for at in [&desktop, &menu] {
                write_at(at, &utf16(foreign));
                assert!(
                    !proven(Platform::Windows, &paths, Some(&desktop_dir)),
                    "{foreign} at {}",
                    at.display()
                );
                std::fs::remove_file(at).expect("clear");
            }
        }
        for at in [&desktop, &menu] {
            write_at(
                at,
                &utf16("GAMELIB-LNK \"gamelib://launch?appName=app&runner=legendary\""),
            );
            assert!(proven(Platform::Windows, &paths, Some(&desktop_dir)));
            std::fs::remove_file(at).expect("clear");
        }
    }

    #[test]
    fn macos_reads_only_a_gamelib_bundle_or_a_desktop_link_to_its_path() {
        let home = FakeHome::new("gamelib-shortcuts-proven-");
        let paths = proof_paths(&home);
        let (desktop, menu) = shortcut_files(Platform::Mac, &paths, "Plain Game", "app", None);
        let (desktop, menu) = (desktop.expect("desktop"), menu.expect("menu"));
        // A bundle that is only `Contents/MacOS`, and a regular file at the bundle path.
        std::fs::create_dir_all(menu.join("Contents").join("MacOS")).expect("a bare bundle");
        assert!(!proven(Platform::Mac, &paths, None), "a bare bundle");
        std::fs::remove_dir_all(&menu).expect("clear");
        write_at(&menu, b"not a bundle");
        assert!(!proven(Platform::Mac, &paths, None), "a file at the path");
        std::fs::remove_file(&menu).expect("clear");
        // A dangling Desktop link whose target is exactly the bundle path is GameLib's (261026-ctm).
        if link(&menu, &desktop) {
            assert!(!menu.exists() && proven(Platform::Mac, &paths, None));
            std::fs::remove_file(&desktop)
                .or_else(|_| std::fs::remove_dir(&desktop))
                .expect("clear");
            let gone = home.root().join("Applications").join("gone.app");
            if link(&gone, &desktop) {
                assert!(!proven(Platform::Mac, &paths, None), "a link anywhere else");
                std::fs::remove_file(&desktop)
                    .or_else(|_| std::fs::remove_dir(&desktop))
                    .expect("clear");
            }
        }
        crate::mac::write_mac_app(
            &paths,
            "Plain Game",
            "app",
            "legendary",
            &paths.shell_exe,
            None,
            &[],
        )
        .expect("GameLib's bundle");
        assert!(proven(Platform::Mac, &paths, None));
    }

    #[tokio::test]
    async fn the_mount_probe_answers_from_the_proofs() {
        let home = FakeHome::new("gamelib-shortcuts-proven-");
        let mut ctx = windows_ctx(&home, None);
        ctx.platform = Platform::Mac;
        ctx.paths.shell_exe = PathBuf::from("/fake/GameLib");
        let (_, menu) = shortcut_files(Platform::Mac, &ctx.paths, "Plain Game", "app", None);
        let menu = menu.expect("menu");
        std::fs::create_dir_all(menu.join("Contents").join("MacOS")).expect("a bare bundle");
        assert!(!shortcuts_exist(&ctx, "app", Some("Plain Game")).await);
        std::fs::remove_dir_all(&menu).expect("clear");
        crate::mac::write_mac_app(
            &ctx.paths,
            "Plain Game",
            "app",
            "legendary",
            &ctx.paths.shell_exe,
            None,
            &[],
        )
        .expect("GameLib's bundle");
        assert!(shortcuts_exist(&ctx, "app", Some("Plain Game")).await);
    }

    #[tokio::test]
    async fn linux_and_macos_never_spawn_a_registry_query() {
        let home = FakeHome::new("gamelib-shortcuts-exists-");
        for platform in [Platform::Linux, Platform::Mac] {
            let runner = Arc::new(ScriptedRunner::answering(SpecOutput::default()));
            let mut ctx = windows_ctx(&home, Some(Arc::clone(&runner)));
            ctx.platform = platform;
            assert!(!shortcuts_exist(&ctx, "app", Some("Plain Game")).await);
            assert!(runner.spawns().is_empty());
        }
    }
}
