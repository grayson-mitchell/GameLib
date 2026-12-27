//! Linux: makes GameLib's own `gamelib://` handler entry readable by `xdg-open`'s generic opener.
//!
//! The deep-link plugin writes `Exec="/path/GameLib.AppImage" %u`. The quotes are valid, but on a desktop that
//! `xdg-open` does not know (xdg-utils 1.1.3 on COSMIC) it reads the entry itself, takes the quotes as part of the
//! program's name, finds no such program and fails with exit 4. Every game shortcut goes through `xdg-open`, so none
//! of them worked there. Quotes are only needed around reserved characters, so a path without any is written bare.
//!
//! A path that does need quotes stays quoted: that opener splits on spaces and has no form that would work, while the
//! desktops with an opener of their own read the quotes correctly.

use std::path::Path;

use gamelib_store::atomic::{write_atomic, Durability};

/// Whether `path` means the same bare as quoted, both to the desktop entry format and to `xdg-open`'s shell code.
/// An allow list: what is not known to be safe keeps its quotes.
fn is_safe_bare(path: &str) -> bool {
    path.starts_with('/')
        && path
            .chars()
            .all(|c| c.is_alphanumeric() || "/._-+,:@".contains(c))
}

/// `text` with each `Exec="<path>" %u` line written as `Exec=<path> %u`, or `None` when there is nothing to change.
fn without_needless_quotes(text: &str) -> Option<String> {
    let mut changed = false;
    let out: String = text
        .split_inclusive('\n')
        .map(|line| {
            let body = line.trim_end_matches(['\n', '\r']);
            let bare = body
                .strip_prefix("Exec=\"")
                .and_then(|rest| rest.strip_suffix("\" %u"))
                .filter(|path| is_safe_bare(path));
            match bare {
                Some(path) => {
                    changed = true;
                    format!("Exec={path} %u{}", &line[body.len()..])
                }
                None => line.to_string(),
            }
        })
        .collect();
    changed.then_some(out)
}

/// Rewrites the handler entry at `file` without needless quotes. The plugin puts them back at every start, so this
/// runs after every registration.
pub(crate) fn unquote_handler_entry(file: &Path) -> std::io::Result<()> {
    let text = std::fs::read_to_string(file)?;
    match without_needless_quotes(&text) {
        Some(fixed) => write_atomic(file, fixed.as_bytes(), Durability::Synced),
        None => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scratch(name: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "gamelib-deep-link-entry-{name}-{}",
            std::process::id()
        ));
        std::fs::create_dir_all(&dir).expect("scratch dir");
        dir
    }

    fn entry(exec: &str) -> String {
        format!(
            "[Desktop Entry]\nType=Application\nName=GameLib\nExec={exec}\nTerminal=false\n\
             MimeType=x-scheme-handler/gamelib\nNoDisplay=true\n"
        )
    }

    #[test]
    fn a_plain_path_loses_its_quotes_and_nothing_else_changes() {
        for path in [
            "/home/u/Applications/GameLib.AppImage",
            "/usr/bin/gamelib-shell",
            "/home/zoë/GameLib_0.16.1-x86_64.AppImage",
        ] {
            assert_eq!(
                without_needless_quotes(&entry(&format!("\"{path}\" %u"))),
                Some(entry(&format!("{path} %u")))
            );
        }
    }

    #[test]
    fn a_path_that_needs_its_quotes_keeps_them() {
        for path in [
            "/home/u/My Games/GameLib.AppImage",
            "/home/u/a$b/GameLib.AppImage",
            "/home/u/a%b/GameLib.AppImage",
            "/home/u/a=b/GameLib.AppImage",
            "/home/u/GameLib(1).AppImage",
            "/home/u/[x]/GameLib.AppImage",
            "/home/u/a\\\\b/GameLib.AppImage",
            "/home/u/a\" \"b",
            "relative/GameLib.AppImage",
            "",
        ] {
            assert_eq!(
                without_needless_quotes(&entry(&format!("\"{path}\" %u"))),
                None,
                "{path}"
            );
        }
    }

    #[test]
    fn a_bare_or_unknown_line_is_left_alone() {
        assert_eq!(without_needless_quotes(&entry("/usr/bin/gamelib %u")), None);
        assert_eq!(
            without_needless_quotes(&entry("\"/usr/bin/gamelib\" --flag %u")),
            None
        );
    }

    #[test]
    fn the_file_is_rewritten_once_and_then_stays() {
        let dir = scratch("rewrite");
        let file = dir.join("gamelib-shell-handler.desktop");
        std::fs::write(&file, entry("\"/opt/GameLib.AppImage\" %u")).expect("write");
        for _ in 0..2 {
            unquote_handler_entry(&file).expect("rewrite");
            assert_eq!(
                std::fs::read_to_string(&file).expect("read"),
                entry("/opt/GameLib.AppImage %u")
            );
        }
        assert_eq!(std::fs::read_dir(&dir).expect("list").count(), 1);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_missing_entry_is_an_error_the_caller_can_log() {
        let dir = scratch("missing");
        assert!(unquote_handler_entry(&dir.join("none.desktop")).is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
