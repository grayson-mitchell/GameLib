//! The Linux `.desktop` writer. Ported from the `linux` arm of `addShortcuts`
//! (`backend/shortcuts/shortcuts/shortcuts.ts`).
//!
//! The same text is written to two places, the Desktop folder (mode 0o777, so a file manager treats
//! it as a trusted launcher) and `~/.local/share/applications` (the default mode). The text is the
//! TypeScript's template, pinned by the `golden/text` replay, with two deliberate differences
//! (quick 261128-r51) recorded per case in `golden/text/deltas.json`:
//!
//! - `Exec=` carries the percent-encoded launch URL (the `.lnk` arm's encoding), every `%` written
//!   `%%`, inside double quotes. The Desktop Entry spec reserves `?` and `&` (which the URL always
//!   holds) and gives `%` to field codes, so the TypeScript's raw, unquoted URL broke the launch for a
//!   name holding a space, `&` or `%`. `protocol.ts` decodes the URL with `searchParams.get`. Fixed by
//!   quick 261128-r51, which closed
//!   `.planning/todos/completed/2026-11-28-linux-desktop-exec-writes-app-name-and-runner-unencoded.md`.
//! - `Name=` writes the title's backslash, newline, tab and carriage return with the spec's string
//!   escapes, where the TypeScript wrote them raw and a newline started a new key.
//!
//! `proof.rs` proves both `Exec=` forms GameLib's, the quoted one written here and the legacy unquoted
//! one already on users' disks, so `remove` deletes either and an add rewrites either.
//!
//! Quick 261203-7fz changes what an add may overwrite. The TypeScript, and this port before that quick,
//! opened the file with `create + truncate`: whatever stood at the path was replaced, and a symlink was
//! written through. Now an existing item is rewritten only when `is_gamelib_desktop_file` proves GameLib
//! wrote it, which includes another game's GameLib entry of the same sanitized name, because the proof does
//! not tell games apart. Anything else is refused ([`WriteRefused::Unproven`]) and left in place: another
//! launcher's entry, a folder, a symlink (dangling or not), and an entry holding a `heroic://` URL, which
//! Heroic and the pre-rebrand `gamelib-v0.1` wrote with the same bytes. No recorded golden seeds an
//! existing file and the oracle is gone (94-24), so there is no `deltas.json` entry; the delta is recorded
//! here in prose, as quick 261128-t0m did for macOS, and the op-level cases are in
//! `tests/golden_add.rs`. Closes
//! `.planning/todos/completed/2026-11-28-linux-and-windows-shortcut-add-overwrites-a-same-named-file-gamelib-did-not-write.md`.
//!
//! One behaviour of the TypeScript is reproduced on purpose and recorded in the 94-14 summary: the
//! parent folder is not created. A missing Desktop or applications folder is a failed write, as in the
//! TypeScript.

use std::fs;
use std::io::Write;
use std::path::Path;
use std::time::Duration;

use gamelib_core::process::{ProcSpec, SpecRunner};

use crate::launch_url::launch_url;
use crate::proof::{is_gamelib_desktop_file, judge_write_target, WriteRefused, WriteTarget};

/// The Desktop copy's mode (`writeFile(..., { mode: 0o777 })`). The umask applies, as it does to
/// Node's `mode` option, and only when the file is created.
pub const DESKTOP_COPY_MODE: u32 = 0o777;

/// How long `gio` gets to mark a shortcut before it is ended.
const MARK_TRUSTED_TIMEOUT: Duration = Duration::from_secs(5);

/// The one argument `Exec=xdg-open` hands the protocol handler: the percent-encoded launch URL (the
/// `.lnk` arm's encoder), every `%` written `%%`, inside double quotes.
///
/// The Desktop Entry spec (`exec-variables`) says "If an argument contains a reserved character the
/// argument must be quoted", and the URL always holds `?` and `&`, both reserved, so it is always quoted.
/// "Quoting must be done by enclosing the argument between double quotes and escaping the double quote
/// character, backtick character, dollar sign and backslash character": the encoder never emits any of
/// those four (it leaves only letters, digits and `-_.!~*'()`), so nothing inside the quotes needs a
/// backslash, and `'` stays literal inside double quotes. "Implementations must undo quoting before
/// expanding field codes" and "Literal percentage characters must be escaped as %%": the encoded URL is
/// full of `%XX`, which a launcher would read as a field code (GLib drops an unknown one, so `a%20b`
/// would arrive as `a0b`), so each `%` is written `%%`.
pub(crate) fn exec_launch_arg(app_name: &str, runner: &str) -> String {
    let url = launch_url(app_name, runner, true).replace('%', "%%");
    format!("\"{url}\"")
}

/// The `Name=` value: the title with the Desktop Entry spec's string escapes (`basic-format`, "Value
/// types") for the four characters a raw value cannot carry. A backslash is written as two (first, so the
/// escapes below are not doubled), and LF, TAB and CR as backslash-n, backslash-t and backslash-r: a raw
/// newline starts a new line, which makes the whole key file invalid or lets a title inject a key, and a
/// raw backslash before a letter is read as an escape (`C:\new` would read back with a newline in it).
/// Every other character stays as the TypeScript wrote it. Leading and trailing spaces stay too: a parser
/// may trim them, which is cosmetic and breaks neither the file nor the launch. `Icon=` is still not
/// escaped: it is a path GameLib builds (and the `-icon` golden replays on a Windows host fill it with
/// backslashes). [`desktop_entry`] drops it instead when it holds a control character (WR-04).
fn name_value(title: &str) -> String {
    let mut out = String::with_capacity(title.len());
    for c in title.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\t' => out.push_str("\\t"),
            '\r' => out.push_str("\\r"),
            other => out.push(other),
        }
    }
    out
}

/// The `.desktop` text: `Icon=` only when an icon was found, `Exec=` with the quoted launch URL.
pub fn desktop_entry(title: &str, app_name: &str, runner: &str, icon: Option<&Path>) -> String {
    let name = name_value(title);
    let launch = exec_launch_arg(app_name, runner);
    // A control character would start a new line or add a key (WR-04, 94-REVIEW.md). The line is left out,
    // never escaped or cut: an escaped path names a file that does not exist, and a missing icon is harmless.
    let icon_line = icon
        .map(|icon| icon.to_string_lossy())
        .filter(|icon| !icon.chars().any(char::is_control))
        .map(|icon| format!("Icon={icon}\n"))
        .unwrap_or_default();
    format!(
        "[Desktop Entry]\nName={name}\nExec=xdg-open {launch}\nTerminal=false\nType=Application\n{icon_line}Categories=Game;\n"
    )
}

/// Writes the `.desktop` file at `path`. `mode` is the creation mode (`Some(DESKTOP_COPY_MODE)` for
/// the Desktop copy, `None` for the default); it is ignored off Unix.
///
/// What stands at `path` is judged first ([`judge_write_target`] with [`is_gamelib_desktop_file`]): a path
/// that is absent is created, with `create_new` so a file or link that appears after the check is neither
/// overwritten nor followed; a file GameLib provably wrote is rewritten; anything else (another launcher's
/// entry, a folder, a link) is [`WriteRefused::Unproven`] and nothing is opened.
pub fn write_desktop_file(
    path: &Path,
    title: &str,
    app_name: &str,
    runner: &str,
    icon: Option<&Path>,
    mode: Option<u32>,
) -> Result<(), WriteRefused> {
    let target = judge_write_target(path, is_gamelib_desktop_file)?;
    let text = desktop_entry(title, app_name, runner, icon);
    let mut options = fs::OpenOptions::new();
    options.write(true);
    match target {
        WriteTarget::Absent => options.create_new(true),
        WriteTarget::Ours => options.create(true).truncate(true),
    };
    #[cfg(unix)]
    if let Some(mode) = mode {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(mode);
    }
    #[cfg(not(unix))]
    let _ = mode;
    let failed = |e: std::io::Error| WriteRefused::Failed(e.to_string());
    let mut file = options.open(path).map_err(failed)?;
    file.write_all(text.as_bytes()).map_err(|e| {
        // A half-written entry cannot be proven, so a leftover would make every later add refuse it.
        drop(file);
        let _ = fs::remove_file(path);
        failed(e)
    })
}

/// Marks the Desktop copy GameLib has just written as trusted (`metadata::trusted`, what "Allow Launching"
/// sets). GNOME's desktop icons refuse to start a launcher without it, executable or not. Only ever called
/// for a file [`write_desktop_file`] wrote. The file works without the mark on other desktops, and `gio` may
/// be missing there, so a failure is the caller's to log and never a failed shortcut. The reason holds no path.
pub async fn mark_trusted(proc: &dyn SpecRunner, path: &Path) -> Result<(), String> {
    let path = path.to_str().ok_or("the path is not UTF-8")?;
    let mut spec = ProcSpec::new("shortcuts-trust", "gio");
    spec.argv = ["set", path, "metadata::trusted", "true"]
        .map(str::to_string)
        .to_vec();
    spec.timeout = Some(MARK_TRUSTED_TIMEOUT);
    let out = proc.run(spec, None).await;
    match out.code {
        Some(0) => Ok(()),
        Some(code) => Err(format!("gio exited {code}")),
        None if out.timed_out => Err("gio did not exit in time".to_string()),
        None if out.cancelled => Err("gio was stopped by shutdown".to_string()),
        None => Err("gio could not run".to_string()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gamelib_testutil::FakeHome;

    #[test]
    fn the_entry_has_an_icon_line_only_when_there_is_an_icon() {
        let with = desktop_entry("T", "a", "r", Some(Path::new("/i/a.jpg")));
        let without = desktop_entry("T", "a", "r", None);
        assert!(with.contains("\nIcon=/i/a.jpg\nCategories=Game;\n"));
        assert!(!without.contains("Icon="));
        assert_eq!(with.replace("Icon=/i/a.jpg\n", ""), without);
        assert!(without.starts_with("[Desktop Entry]\nName=T\nExec=xdg-open \"gamelib://launch?"));
        assert!(without.ends_with("Type=Application\nCategories=Game;\n"));
    }

    #[test]
    fn the_name_line_escapes_backslash_newline_tab_and_return() {
        let title = "a\\b\nc\td\re";
        let text = desktop_entry(title, "x", "y", None);
        assert!(
            text.starts_with("[Desktop Entry]\nName=a\\\\b\\nc\\td\\re\nExec="),
            "{text:?}"
        );
        let plain = "Plain: A/B*C?D \"E\" <F> | é 🎮 ";
        assert!(desktop_entry(plain, "x", "y", None).contains(&format!("\nName={plain}\nExec=")));
    }

    #[test]
    fn the_exec_argument_holds_nothing_the_double_quotes_must_escape() {
        let samples: Vec<String> = (0u8..=127)
            .map(|b| char::from(b).to_string())
            .chain([
                "ünï-日本".to_string(),
                "🎮-𝒳".to_string(),
                "100%%u %f".to_string(),
            ])
            .collect();
        for sample in &samples {
            let arg = exec_launch_arg(sample, sample);
            assert!(
                arg.starts_with('"') && arg.ends_with('"'),
                "{sample:?}: {arg}"
            );
            let inner = &arg[1..arg.len() - 1];
            assert!(!inner.contains(['"', '`', '$', '\\']), "{sample:?}: {arg}");
            // Every % is half of a %% pair.
            let mut chars = inner.chars();
            while let Some(c) = chars.next() {
                if c == '%' {
                    assert_eq!(chars.next(), Some('%'), "{sample:?}: {arg}");
                }
            }
        }
    }

    #[test]
    fn a_missing_parent_folder_is_a_failed_write_not_a_created_folder() {
        let home = FakeHome::new("gamelib-linux-");
        let path = home.root().join("no-such-dir").join("T.desktop");
        assert!(write_desktop_file(&path, "T", "a", "r", None, None).is_err());
        assert!(!home.root().join("no-such-dir").exists());
    }

    #[test]
    fn an_unproven_item_is_refused_and_left_untouched() {
        let home = FakeHome::new("gamelib-linux-");
        let path = home.root().join("T.desktop");
        let theirs = "[Desktop Entry]\nName=Theirs\nExec=/usr/bin/foreign\n";
        fs::write(&path, theirs).expect("their entry");
        assert_eq!(
            write_desktop_file(&path, "T", "a", "r", None, None),
            Err(WriteRefused::Unproven(path.clone()))
        );
        assert_eq!(fs::read_to_string(&path).expect("read"), theirs);
    }

    #[test]
    fn a_link_at_the_path_is_refused_and_never_written_through() {
        let home = FakeHome::new("gamelib-linux-");
        let ci = std::env::var_os("CI").is_some();
        let link_to = |target: &Path, link: &Path| {
            #[cfg(unix)]
            let made = std::os::unix::fs::symlink(target, link);
            #[cfg(windows)]
            let made = std::os::windows::fs::symlink_file(target, link);
            gamelib_testutil::require_link(made, "a .desktop symlink", ci)
        };
        // A link to a real GameLib entry elsewhere: the real file is not rewritten through the link.
        let real = home.root().join("real.desktop");
        write_desktop_file(&real, "Real", "a", "r", None, None).expect("a real entry");
        let real_bytes = fs::read(&real).expect("real bytes");
        let live = home.root().join("live.desktop");
        if link_to(&real, &live) {
            assert_eq!(
                write_desktop_file(&live, "T", "a", "r", None, None),
                Err(WriteRefused::Unproven(live.clone()))
            );
            assert!(fs::symlink_metadata(&live)
                .expect("the link")
                .file_type()
                .is_symlink());
            assert_eq!(fs::read(&real).expect("real bytes"), real_bytes);
        }
        // A dangling link: nothing is created at its target.
        let gone = home.root().join("gone.desktop");
        let dangling = home.root().join("dangling.desktop");
        if link_to(&gone, &dangling) {
            assert_eq!(
                write_desktop_file(&dangling, "T", "a", "r", None, None),
                Err(WriteRefused::Unproven(dangling.clone()))
            );
            assert!(fs::symlink_metadata(&dangling)
                .expect("the link")
                .file_type()
                .is_symlink());
            assert!(!gone.exists(), "the dangling target was created");
        }
    }

    #[test]
    fn rewriting_truncates_the_file() {
        let home = FakeHome::new("gamelib-linux-");
        let path = home.root().join("T.desktop");
        write_desktop_file(&path, "A long first title", "a", "r", None, None).expect("first");
        write_desktop_file(&path, "T", "a", "r", None, None).expect("second");
        assert_eq!(
            fs::read_to_string(&path).expect("read"),
            desktop_entry("T", "a", "r", None)
        );
    }
}
