//! The host-path helpers of `gamelib_gog::testing` (92-27, Decision A), both host arms on every OS.
//!
//! The vectors are the exact strings windows-latest printed in run 49049417490: a darwin recording replayed on a
//! Windows host reads `<HOME>/Library/Application Support/GameLib\gog_store\auth.json` where the recording has `/`.
#![cfg(feature = "testing")]

use gamelib_gog::testing::{
    host_form, host_form_value, plain_root, slash_after_placeholders, HOST_WINDOWS,
    PATH_PLACEHOLDERS,
};
use serde_json::json;

#[test]
fn a_windows_host_reads_a_path_with_a_space_as_one_path() {
    let text = "<HOME>/Library/Application Support/GameLib\\gog_store\\auth.json";
    assert_eq!(
        host_form(text, PATH_PLACEHOLDERS, true),
        "<HOME>/Library/Application Support/GameLib/gog_store/auth.json"
    );
}

#[test]
fn any_other_host_keeps_every_byte() {
    for text in [
        "<HOME>/Library/Application Support/GameLib\\gog_store\\auth.json",
        "<BIN>/<ARCH>\\darwin\\gogdl",
        "Start-Process -FilePath '<TOOLS>\\redist\\gog/x.exe' -ArgumentList 'a\\b'",
    ] {
        assert_eq!(host_form(text, PATH_PLACEHOLDERS, false), text);
    }
}

#[test]
fn the_bin_arch_path_is_all_slashes_on_a_windows_host() {
    assert_eq!(
        host_form("<BIN>/<ARCH>\\darwin\\gogdl", PATH_PLACEHOLDERS, true),
        "<BIN>/<ARCH>/darwin/gogdl"
    );
}

#[test]
fn text_with_no_placeholder_before_it_keeps_its_backslashes() {
    for text in [
        "%APPDATA%\\..\\LocalLow/Oracle",
        "reg add HKEY_CLASSES_ROOT\\com",
    ] {
        assert_eq!(host_form(text, PATH_PLACEHOLDERS, true), text);
    }
}

#[test]
fn only_the_first_quoted_path_of_a_command_is_converted() {
    assert_eq!(
        host_form(
            "Start-Process -FilePath '<TOOLS>\\redist\\gog/x.exe' -ArgumentList 'a\\b'",
            PATH_PLACEHOLDERS,
            true
        ),
        "Start-Process -FilePath '<TOOLS>/redist/gog/x.exe' -ArgumentList 'a\\b'"
    );
}

#[test]
fn a_path_ends_at_a_newline_and_the_next_placeholder_starts_a_new_path() {
    assert_eq!(
        host_form("<HOME>\\a b\\c\nC:\\keep\\this", PATH_PLACEHOLDERS, true),
        "<HOME>/a b/c\nC:\\keep\\this"
    );
    assert_eq!(
        host_form("<HOME>\\a\\b <CONFIG>\\c\\d", PATH_PLACEHOLDERS, true),
        "<HOME>/a/b <CONFIG>/c/d"
    );
}

#[test]
fn host_form_value_converts_every_string_and_no_key() {
    let value = json!({
        "location": "<HOME>\\Games\\Capture Title/saves",
        "nested": ["<CONFIG>\\x\\y", 7, null],
        "<HOME>\\key": "plain"
    });
    assert_eq!(
        host_form_value(&value, PATH_PLACEHOLDERS, true),
        json!({
            "location": "<HOME>/Games/Capture Title/saves",
            "nested": ["<CONFIG>/x/y", 7, null],
            "<HOME>\\key": "plain"
        })
    );
    assert_eq!(host_form_value(&value, PATH_PLACEHOLDERS, false), value);
}

#[test]
fn slash_after_placeholders_keeps_the_91_vectors() {
    assert_eq!(
        slash_after_placeholders(
            "<TOOLS>\\redist\\legendary/EAappInstaller.exe",
            PATH_PLACEHOLDERS
        ),
        "<TOOLS>/redist/legendary/EAappInstaller.exe"
    );
    assert_eq!(
        slash_after_placeholders(
            "\"path\": \"<BIN>\\\\x64\\\\win32\\\\a.exe\"",
            PATH_PLACEHOLDERS
        ),
        "\"path\": \"<BIN>/x64/win32/a.exe\""
    );
    // Whitespace still ends its tail, on every host.
    assert_eq!(
        slash_after_placeholders("<HOME>\\a b\\c", PATH_PLACEHOLDERS),
        "<HOME>/a b\\c"
    );
}

#[test]
fn plain_root_drops_a_verbatim_prefix_and_nothing_else() {
    assert_eq!(
        plain_root("\\\\?\\C:\\Users\\runneradmin\\AppData\\Local\\Temp\\.tmpJUtFsF"),
        "C:\\Users\\runneradmin\\AppData\\Local\\Temp\\.tmpJUtFsF"
    );
    assert_eq!(plain_root("\\\\?\\UNC\\srv\\share\\x"), "\\\\srv\\share\\x");
    assert_eq!(
        plain_root("/private/var/folders/x"),
        "/private/var/folders/x"
    );
    assert_eq!(plain_root("C:\\x"), "C:\\x");
}

#[test]
fn host_windows_is_the_build_target() {
    assert_eq!(HOST_WINDOWS, cfg!(windows));
}

#[test]
fn every_placeholder_the_goldens_use_is_listed() {
    for token in [
        "<HOME>",
        "<CONFIG>",
        "<BIN>",
        "<ARCH>",
        "<TOOLS>",
        "<SCRATCH>",
        "<INSTALL>",
    ] {
        assert!(PATH_PLACEHOLDERS.contains(&token), "{token} is missing");
    }
}
