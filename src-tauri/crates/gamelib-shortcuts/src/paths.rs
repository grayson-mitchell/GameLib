//! Where a game's shortcut files live: the Desktop item and the Applications or Start Menu item, per
//! operating system. Ported from `shortcutFiles` (`backend/shortcuts/shortcuts/shortcuts.ts`).
//!
//! Every title goes through [`crate::sanitize::sanitize_filename`] (T-94-20) and is joined only under
//! a root the shell supplied in [`ShortcutPaths`]; the crate guesses no root. A title that sanitizes to
//! nothing (`CON`, `...`) is named by the game's sanitized app name instead (quick 261129-cn1), so no
//! path has an empty file stem and two such games never share one file. Pinned to the TS by the
//! `golden/paths` replay on every OS, plus `golden/paths/deltas.json` for that fallback.
//!
//! The Linux and Windows arms build their paths by string concatenation, exactly as the TS template
//! strings do: the separator is part of the answer on every host, not something the host decides.

use std::path::{Path, PathBuf};

use crate::ctx::{Platform, ShortcutPaths};
use crate::sanitize::sanitize_filename;

/// The file stem a game's shortcut files carry: the sanitized `title`, or the sanitized `app_name` when the
/// title sanitizes to nothing (`CON`, `NUL.txt`, `...`, only removed characters, or no title). `None` when
/// both sanitize to nothing, and then no shortcut path exists at all.
///
/// The fallback is sanitized like the title (T-94-20), so a hostile app name stays one file name. Quick
/// 261129-cn1: the TS joined the empty name into a stem-less `.desktop`/`.lnk`/`.app`, so two such games
/// shared one file and removing either deleted the other's.
pub fn shortcut_stem(title: &str, app_name: &str) -> Option<String> {
    [title, app_name]
        .into_iter()
        .map(sanitize_filename)
        .find(|stem| !stem.is_empty())
}

/// `(desktop file, menu file)` for `title`, as `shortcutFiles` answers, with `app_name` naming the files
/// when the title sanitizes to nothing (see [`shortcut_stem`]). `(None, None)` when neither does.
///
/// - Linux: `<desktop>/<title>.desktop` and `<home>/.local/share/applications/<title>.desktop`.
/// - Windows: `<windows_desktop>\<title>.lnk` and `<appData>\Microsoft\Windows\Start Menu\Programs\<title>.lnk`.
///   With no `windows_desktop` (the registry could not answer) there is NO Desktop path: never a
///   guessed `<home>\Desktop`, which does not exist on a OneDrive-redirected profile (quick 261111-aq4).
/// - macOS: `<home>/Desktop/<title>.app` and `<home>/Applications/<title>.app`.
///
/// Pinned by `golden/paths` plus its `deltas.json` (the app-name fallback).
pub fn shortcut_files(
    platform: Platform,
    paths: &ShortcutPaths,
    title: &str,
    app_name: &str,
    windows_desktop: Option<&Path>,
) -> (Option<PathBuf>, Option<PathBuf>) {
    let Some(stem) = shortcut_stem(title, app_name) else {
        return (None, None);
    };
    files_named(platform, paths, &stem, windows_desktop)
}

/// The stem-less `(desktop file, menu file)` the code before quick 261129-cn1 wrote for a non-empty `title`
/// that sanitizes to nothing (`CON`, `NUL.txt`, `...`): `<Desktop>/.desktop`, `<Start Menu>\.lnk`,
/// `<home>/Applications/.app` and so on, laid out exactly as [`shortcut_files`] lays out a named pair.
/// `(None, None)` for every other title, including an empty one: only those games ever had a stem-less file.
///
/// No writer produces these paths any more ([`shortcut_files`] never returns one). Only `remove` reads them,
/// and deletes one only after a proof attributes its content to the game being removed (quick 261204-nng):
/// two such games shared one stem-less file, so the path alone says nothing about whose it is.
pub fn legacy_stemless_files(
    platform: Platform,
    paths: &ShortcutPaths,
    title: &str,
    windows_desktop: Option<&Path>,
) -> (Option<PathBuf>, Option<PathBuf>) {
    if title.is_empty() || !sanitize_filename(title).is_empty() {
        return (None, None);
    }
    files_named(platform, paths, "", windows_desktop)
}

/// The per-platform pair for a file `stem`, the one layout [`shortcut_files`] and
/// [`legacy_stemless_files`] share.
fn files_named(
    platform: Platform,
    paths: &ShortcutPaths,
    title: &str,
    windows_desktop: Option<&Path>,
) -> (Option<PathBuf>, Option<PathBuf>) {
    match platform {
        Platform::Linux => {
            let desktop = format!(
                "{}/{title}.desktop",
                paths.linux_desktop().to_string_lossy()
            );
            let menu = format!(
                "{}/.local/share/applications/{title}.desktop",
                paths.user_home.to_string_lossy()
            );
            (Some(PathBuf::from(desktop)), Some(PathBuf::from(menu)))
        }
        Platform::Windows => {
            let desktop = windows_desktop
                .map(|dir| PathBuf::from(format!("{}\\{title}.lnk", dir.to_string_lossy())));
            let menu = paths.app_data.as_ref().map(|app_data| {
                PathBuf::from(format!(
                    "{}\\Microsoft\\Windows\\Start Menu\\Programs\\{title}.lnk",
                    app_data.to_string_lossy()
                ))
            });
            (desktop, menu)
        }
        Platform::Mac => (
            Some(paths.user_home.join("Desktop").join(format!("{title}.app"))),
            Some(
                paths
                    .user_home
                    .join("Applications")
                    .join(format!("{title}.app")),
            ),
        ),
    }
}

/// JavaScript's `\s`, the whitespace the `user-dirs.dirs` line pattern allows around its tokens.
fn is_js_space(c: char) -> bool {
    matches!(
        c,
        ' ' | '\t' | '\n' | '\u{0B}' | '\u{0C}' | '\r' | '\u{A0}' | '\u{1680}' | '\u{2000}'
            ..='\u{200A}'
                | '\u{2028}'
                | '\u{2029}'
                | '\u{202F}'
                | '\u{205F}'
                | '\u{3000}'
                | '\u{FEFF}'
    )
}

/// JavaScript's `.` does not match a line terminator.
fn is_js_line_terminator(c: char) -> bool {
    matches!(c, '\n' | '\r' | '\u{2028}' | '\u{2029}')
}

/// Node's `path.posix.normalize`: collapses `//`, `.` and `..`, keeps a trailing slash.
fn posix_normalize(path: &str) -> String {
    if path.is_empty() {
        return ".".to_string();
    }
    let absolute = path.starts_with('/');
    let trailing = path.ends_with('/');
    let mut stack: Vec<&str> = Vec::new();
    for segment in path.split('/') {
        match segment {
            "" | "." => {}
            ".." => {
                if stack.last().is_some_and(|last| *last != "..") {
                    stack.pop();
                } else if !absolute {
                    stack.push("..");
                }
            }
            other => stack.push(other),
        }
    }
    let mut out = stack.join("/");
    if out.is_empty() && !absolute {
        out.push('.');
    }
    if !out.is_empty() && trailing {
        out.push('/');
    }
    if absolute {
        format!("/{out}")
    } else {
        out
    }
}

/// The Linux Desktop folder `user-dirs.dirs` names (`XDG_DESKTOP_DIR`), ported from `parseUserDirs`
/// (`knownFolders.ts`), which mirrors GLib's own reader: a value must be double-quoted and start with
/// `$HOME` (followed by `/` or the closing quote) or `/`; anything else is skipped. A backslash escapes the
/// next character, a trailing slash is stripped, and a later valid line overrides an earlier one.
pub fn user_dirs_desktop(content: &str, home: &Path) -> Option<PathBuf> {
    user_dirs_value("XDG_DESKTOP_DIR", content, home)
}

/// The Linux Documents folder `user-dirs.dirs` names (`XDG_DOCUMENTS_DIR`), read by the same rules as
/// [`user_dirs_desktop`] (92.3-11: the shell's `getDefaultSavePath` reads Documents itself).
pub fn user_dirs_documents(content: &str, home: &Path) -> Option<PathBuf> {
    user_dirs_value("XDG_DOCUMENTS_DIR", content, home)
}

/// The value of one `XDG_*_DIR` key of `user-dirs.dirs`, by [`user_dirs_desktop`]'s rules.
fn user_dirs_value(key: &str, content: &str, home: &Path) -> Option<PathBuf> {
    let mut found: Option<String> = None;
    for piece in content.split('\n') {
        let line = piece.strip_suffix('\r').unwrap_or(piece);
        // `^\s*(XDG_[A-Z]+_DIR)\s*=\s*"(.*)"\s*$`, for the one key asked.
        let rest = line.trim_start_matches(is_js_space);
        let Some(rest) = rest.strip_prefix(key) else {
            continue;
        };
        let Some(rest) = rest.trim_start_matches(is_js_space).strip_prefix('=') else {
            continue;
        };
        let Some(rest) = rest.trim_start_matches(is_js_space).strip_prefix('"') else {
            continue;
        };
        let Some(quoted) = rest.trim_end_matches(is_js_space).strip_suffix('"') else {
            continue;
        };
        if quoted.chars().any(is_js_line_terminator) {
            continue;
        }
        // `quoted.replace(/\\(.)/g, '$1')`
        let mut value = String::with_capacity(quoted.len());
        let mut chars = quoted.chars();
        while let Some(c) = chars.next() {
            if c == '\\' {
                match chars.next() {
                    Some(next) => value.push(next),
                    None => value.push('\\'),
                }
            } else {
                value.push(c);
            }
        }
        let resolved = if value == "$HOME" || value.starts_with("$HOME/") {
            let joined = format!("{}/{}", home.to_string_lossy(), &value["$HOME".len()..]);
            posix_normalize(&joined)
        } else if value.starts_with('/') {
            value
        } else {
            continue;
        };
        // GLib strips a trailing slash.
        found = Some(if resolved.len() > 1 {
            resolved.trim_end_matches('/').to_string()
        } else {
            resolved
        });
    }
    found.map(PathBuf::from)
}

/// The Linux Desktop folder the TS `resolveKnownFolder` answers, minus its final `<home>/Desktop`
/// fallback (the crate applies that, see [`ShortcutPaths::linux_desktop`]): the exported
/// `XDG_DESKTOP_DIR`, then `user-dirs.dirs`. An empty exported value counts as unset.
pub fn linux_desktop_dir(
    exported: Option<&str>,
    user_dirs_content: Option<&str>,
    home: &Path,
) -> Option<PathBuf> {
    if let Some(dir) = exported.filter(|dir| !dir.is_empty()) {
        return Some(PathBuf::from(dir));
    }
    user_dirs_content.and_then(|content| user_dirs_desktop(content, home))
}

/// The Linux Documents folder the TS `resolveKnownFolder('documents')` answers, minus its final `<home>/Documents`
/// fallback: the exported `XDG_DOCUMENTS_DIR` (an empty value counts as unset), then `user-dirs.dirs`.
pub fn linux_documents_dir(
    exported: Option<&str>,
    user_dirs_content: Option<&str>,
    home: &Path,
) -> Option<PathBuf> {
    if let Some(dir) = exported.filter(|dir| !dir.is_empty()) {
        return Some(PathBuf::from(dir));
    }
    user_dirs_content.and_then(|content| user_dirs_documents(content, home))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn user_dirs_resolves_home_relative_and_absolute_entries_skipping_comments() {
        let home = Path::new("/home/j\u{f6}rg");
        let content = [
            "# This file is written by xdg-user-dirs-update",
            "# If you want to change or add directories, just edit the line you are interested in.",
            "XDG_DESKTOP_DIR=\"$HOME/Schreibtisch\"",
            "XDG_DOCUMENTS_DIR=\"/data/Dokumente\"",
            "",
        ]
        .join("\n");
        assert_eq!(
            user_dirs_desktop(&content, home),
            Some(PathBuf::from("/home/j\u{f6}rg/Schreibtisch"))
        );
        assert_eq!(
            user_dirs_desktop("XDG_DESKTOP_DIR=\"/data/Desk\"", home),
            Some(PathBuf::from("/data/Desk"))
        );
    }

    #[test]
    fn user_dirs_treats_home_slash_as_the_home_itself() {
        let home = Path::new("/home/u");
        assert_eq!(
            user_dirs_desktop("XDG_DESKTOP_DIR=\"$HOME/\"", home),
            Some(PathBuf::from("/home/u"))
        );
        assert_eq!(
            user_dirs_desktop("XDG_DESKTOP_DIR=\"$HOME\"", home),
            Some(PathBuf::from("/home/u"))
        );
    }

    #[test]
    fn user_dirs_unescapes_backslash_escaped_characters() {
        assert_eq!(
            user_dirs_desktop(
                "XDG_DESKTOP_DIR=\"$HOME/My \\\"Desk\\\" top\"",
                Path::new("/home/u")
            ),
            Some(PathBuf::from("/home/u/My \"Desk\" top"))
        );
    }

    #[test]
    fn user_dirs_ignores_relative_unquoted_and_lookalike_values() {
        let home = Path::new("/home/u");
        for line in [
            "XDG_DESKTOP_DIR=\"Desktop\"",
            "XDG_DESKTOP_DIR=$HOME/Desktop",
            "XDG_DESKTOP_DIR=\"$HOMEBOY/Desktop\"",
            "XDG_MUSIC_DIR=\"/music\"",
        ] {
            assert_eq!(user_dirs_desktop(line, home), None, "{line}");
        }
    }

    #[test]
    fn user_dirs_accepts_crlf_and_a_later_valid_line_wins() {
        let home = Path::new("/home/u");
        assert_eq!(
            user_dirs_desktop("XDG_DESKTOP_DIR=\"$HOME/Bureau\"\r\n", home),
            Some(PathBuf::from("/home/u/Bureau"))
        );
        assert_eq!(
            user_dirs_desktop(
                "XDG_DESKTOP_DIR=\"/a\"\nXDG_DESKTOP_DIR=\"/b\"\nXDG_DESKTOP_DIR=\"rel\"\n",
                home
            ),
            Some(PathBuf::from("/b"))
        );
    }

    #[test]
    fn user_dirs_documents_reads_its_own_key_and_the_exported_variable_wins() {
        let home = Path::new("/home/u");
        let content = "XDG_DESKTOP_DIR=\"$HOME/Bureau\"\nXDG_DOCUMENTS_DIR=\"$HOME/Dokumente\"\n";
        assert_eq!(
            user_dirs_documents(content, home),
            Some(PathBuf::from("/home/u/Dokumente"))
        );
        assert_eq!(user_dirs_documents("XDG_DESKTOP_DIR=\"/d\"", home), None);
        assert_eq!(
            user_dirs_desktop(content, home),
            Some(PathBuf::from("/home/u/Bureau"))
        );
        assert_eq!(
            linux_documents_dir(Some("/exported"), Some(content), home),
            Some(PathBuf::from("/exported"))
        );
        assert_eq!(
            linux_documents_dir(Some(""), Some(content), home),
            Some(PathBuf::from("/home/u/Dokumente"))
        );
        assert_eq!(linux_documents_dir(None, None, home), None);
    }

    #[test]
    fn the_exported_variable_beats_user_dirs_and_empty_counts_as_unset() {
        let home = Path::new("/home/u");
        let content = "XDG_DESKTOP_DIR=\"$HOME/Bureau\"";
        assert_eq!(
            linux_desktop_dir(Some("/exported"), Some(content), home),
            Some(PathBuf::from("/exported"))
        );
        assert_eq!(
            linux_desktop_dir(Some(""), Some(content), home),
            Some(PathBuf::from("/home/u/Bureau"))
        );
        assert_eq!(linux_desktop_dir(None, None, home), None);
    }

    fn paths() -> ShortcutPaths {
        ShortcutPaths {
            user_home: PathBuf::from("/home/u"),
            app_data: Some(PathBuf::from("C:\\Users\\u\\AppData\\Roaming")),
            desktop_dir: None,
            ..ShortcutPaths::default()
        }
    }

    #[test]
    fn linux_falls_back_to_home_desktop_and_honours_the_shell_folder() {
        let (desktop, menu) = shortcut_files(Platform::Linux, &paths(), "G", "app", None);
        assert_eq!(desktop, Some(PathBuf::from("/home/u/Desktop/G.desktop")));
        assert_eq!(
            menu,
            Some(PathBuf::from("/home/u/.local/share/applications/G.desktop"))
        );
        let mut moved = paths();
        moved.desktop_dir = Some(PathBuf::from("/home/u/Schreibtisch"));
        let (desktop, _) = shortcut_files(Platform::Linux, &moved, "G", "app", None);
        assert_eq!(
            desktop,
            Some(PathBuf::from("/home/u/Schreibtisch/G.desktop"))
        );
    }

    #[test]
    fn windows_without_a_registry_desktop_has_no_desktop_path() {
        let (desktop, menu) = shortcut_files(Platform::Windows, &paths(), "G", "app", None);
        assert_eq!(desktop, None);
        assert_eq!(
            menu.map(|m| m.to_string_lossy().into_owned()),
            Some(
                "C:\\Users\\u\\AppData\\Roaming\\Microsoft\\Windows\\Start Menu\\Programs\\G.lnk"
                    .to_string()
            )
        );
        let (desktop, _) = shortcut_files(
            Platform::Windows,
            &paths(),
            "G",
            "app",
            Some(Path::new("D:\\OneDrive\\Desktop")),
        );
        assert_eq!(
            desktop.map(|d| d.to_string_lossy().into_owned()),
            Some("D:\\OneDrive\\Desktop\\G.lnk".to_string())
        );
    }

    #[test]
    fn a_hostile_title_stays_one_file_name() {
        let (desktop, menu) =
            shortcut_files(Platform::Linux, &paths(), "../../etc/passwd", "app", None);
        assert_eq!(
            desktop,
            Some(PathBuf::from("/home/u/Desktop/....etcpasswd.desktop"))
        );
        assert_eq!(
            menu,
            Some(PathBuf::from(
                "/home/u/.local/share/applications/....etcpasswd.desktop"
            ))
        );
    }

    #[test]
    fn macos_joins_under_the_home() {
        let (desktop, menu) = shortcut_files(Platform::Mac, &paths(), "G", "app", None);
        assert_eq!(desktop, Some(PathBuf::from("/home/u/Desktop/G.app")));
        assert_eq!(menu, Some(PathBuf::from("/home/u/Applications/G.app")));
    }

    #[test]
    fn a_title_that_sanitizes_to_nothing_is_named_by_the_app_name() {
        for title in ["CON", "NUL.txt", "...", "", "<>|"] {
            assert_eq!(
                shortcut_stem(title, "conapp"),
                Some("conapp".to_string()),
                "{title:?}"
            );
        }
        assert_eq!(shortcut_stem("G", "other"), Some("G".to_string()));
        assert_eq!(shortcut_stem("CON", "con"), None);
        assert_eq!(shortcut_stem("", ""), None);
        // The fallback is sanitized like the title, so a hostile app name stays one file name (T-94-20).
        assert_eq!(shortcut_stem("CON", "a/b"), Some("ab".to_string()));
    }

    #[test]
    fn every_platform_names_a_stemless_title_by_the_app_name_under_the_same_parents() {
        let registry = Some(Path::new("D:\\OneDrive\\Desktop"));
        for (platform, windows_desktop) in [
            (Platform::Linux, None),
            (Platform::Windows, registry),
            (Platform::Windows, None),
            (Platform::Mac, None),
        ] {
            let plain = shortcut_files(platform, &paths(), "G", "other", windows_desktop);
            let stemless = shortcut_files(platform, &paths(), "CON", "conapp", windows_desktop);
            for (plain, stemless) in [(plain.0, stemless.0), (plain.1, stemless.1)] {
                let (plain, stemless) = match (plain, stemless) {
                    (Some(plain), Some(stemless)) => (plain, stemless),
                    (None, None) => continue,
                    other => panic!("{platform:?}: only one of the pair has a path: {other:?}"),
                };
                let (plain, stemless) = (
                    plain.to_string_lossy().replace('\\', "/"),
                    stemless.to_string_lossy().replace('\\', "/"),
                );
                let (plain_parent, plain_name) = plain.rsplit_once('/').expect("a parent");
                let (stemless_parent, stemless_name) = stemless.rsplit_once('/').expect("a parent");
                assert_eq!(stemless_parent, plain_parent, "{platform:?}");
                let ext = plain_name.strip_prefix('G').expect("the plain stem");
                assert_eq!(stemless_name, format!("conapp{ext}"), "{platform:?}");
            }
        }
    }

    #[test]
    fn two_stemless_titles_with_different_app_names_get_disjoint_paths() {
        for platform in [Platform::Linux, Platform::Windows, Platform::Mac] {
            let desktop = Some(Path::new("D:\\Desktop"));
            let a = shortcut_files(platform, &paths(), "CON", "a", desktop);
            let b = shortcut_files(platform, &paths(), "...", "b", desktop);
            assert_ne!(a.0, b.0, "{platform:?}");
            assert_ne!(a.1, b.1, "{platform:?}");
            assert!(a.0.is_some() && a.1.is_some(), "{platform:?}");
        }
    }

    #[test]
    fn when_the_app_name_also_sanitizes_to_nothing_there_is_no_path_at_all() {
        for platform in [Platform::Linux, Platform::Windows, Platform::Mac] {
            let files = shortcut_files(
                platform,
                &paths(),
                "CON",
                "...",
                Some(Path::new("D:\\Desktop")),
            );
            assert_eq!(files, (None, None), "{platform:?}");
        }
    }

    #[test]
    fn only_a_title_that_sanitizes_to_nothing_has_a_legacy_stemless_pair() {
        let registry = Path::new("D:\\OneDrive\\Desktop");
        for title in ["CON", "...", "NUL.txt", "<>|"] {
            assert_eq!(
                legacy_stemless_files(Platform::Linux, &paths(), title, None),
                (
                    Some(PathBuf::from("/home/u/Desktop/.desktop")),
                    Some(PathBuf::from("/home/u/.local/share/applications/.desktop"))
                ),
                "{title:?}"
            );
            let (desktop, menu) =
                legacy_stemless_files(Platform::Windows, &paths(), title, Some(registry));
            assert_eq!(
                desktop.map(|d| d.to_string_lossy().into_owned()),
                Some("D:\\OneDrive\\Desktop\\.lnk".to_string()),
                "{title:?}"
            );
            let menu_lnk =
                "C:\\Users\\u\\AppData\\Roaming\\Microsoft\\Windows\\Start Menu\\Programs\\.lnk";
            assert_eq!(
                menu.map(|m| m.to_string_lossy().into_owned()),
                Some(menu_lnk.to_string()),
                "{title:?}"
            );
            let (desktop, menu) = legacy_stemless_files(Platform::Windows, &paths(), title, None);
            assert_eq!(desktop, None, "{title:?}");
            assert_eq!(
                menu.map(|m| m.to_string_lossy().into_owned()),
                Some(menu_lnk.to_string()),
                "{title:?}"
            );
            assert_eq!(
                legacy_stemless_files(Platform::Mac, &paths(), title, None),
                (
                    Some(PathBuf::from("/home/u/Desktop").join(".app")),
                    Some(PathBuf::from("/home/u/Applications").join(".app"))
                ),
                "{title:?}"
            );
        }
        for title in ["G", ""] {
            for platform in [Platform::Linux, Platform::Windows, Platform::Mac] {
                assert_eq!(
                    legacy_stemless_files(platform, &paths(), title, Some(registry)),
                    (None, None),
                    "{platform:?} {title:?}"
                );
            }
        }
    }
}
