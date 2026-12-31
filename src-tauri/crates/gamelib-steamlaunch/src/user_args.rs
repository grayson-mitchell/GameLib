//! The launch arguments the user typed for one Steam game (the per-game `launcherArgs` setting, quick
//! 261230-vqa).
//!
//! They come last on every route, after Steam's own arguments and a known fix's: a game GameLib starts itself
//! ([`crate::direct`]), the bridge head, `steam.exe -applaunch` in the Steam bottle, and the `steam://` link of a
//! launch through the Steam app ([`crate::play::launch_url`]).
//!
//! The text is split with the lexer every other store's launch uses, so the settings field's own check
//! (`launchOptionsQuoting.ts`) holds here too. A text that does not split refuses the Play before anything
//! starts ([`refused`]). The arguments can hold a password: no log line and no notice carries them.

use gamelib_launch::builders::wrappers::{split, ShlexError};
use serde_json::{Map, Value};

use crate::ports::LaunchCtx;

/// The notice of a Play refused for its arguments.
pub const UNREADABLE_KEY: &str = "gamelib:steam.launchArgumentsUnreadable";
pub const UNREADABLE_DEFAULT: &str =
    "The launch arguments have an unclosed quote or end in a lone backslash. Fix them in the game's settings, then press Play again.";

/// The user's arguments for `app_id`, split into words; empty when none are stored.
pub fn read(ctx: &LaunchCtx, app_id: &str) -> Result<Vec<String>, ShlexError> {
    let settings = ctx.store.game_settings(app_id);
    match settings
        .as_ref()
        .and_then(|s| s.get("launcherArgs"))
        .and_then(Value::as_str)
    {
        Some(text) => split(text),
        None => Ok(Vec::new()),
    }
}

/// [`read`] for a launch [`refused`] has already let through: a text changed since then to one that does not
/// split is left out.
pub fn read_or_none(ctx: &LaunchCtx, app_id: &str) -> Vec<String> {
    let args = read(ctx, app_id).unwrap_or_default();
    if !args.is_empty() {
        log::info!(
            "SteamGame: appId {app_id} has {} launch argument(s) from its settings",
            args.len()
        );
    }
    args
}

/// Whether the stored arguments do not split, which starts nothing. The user is told in a notification.
pub fn refused(ctx: &LaunchCtx, app_id: &str) -> bool {
    if read(ctx, app_id).is_ok() {
        return false;
    }
    log::warn!(
        "SteamGame: appId {app_id} not launched: its launch arguments do not split into words"
    );
    let title = ctx
        .owner
        .entry(app_id)
        .and_then(|e| e.get("title")?.as_str().map(str::to_string))
        .unwrap_or_default();
    let body = ctx
        .catalog
        .t(UNREADABLE_KEY, UNREADABLE_DEFAULT, &Map::new());
    if let Err(reason) = ctx.notifier.show(&title, &body) {
        log::warn!("SteamGame: the launch-arguments notice failed: {reason}");
    }
    true
}

/// `args` as the one percent-encoded segment a `steam://run/<id>//<args>/` link carries. A word that is empty or
/// holds whitespace or a double quote is double-quoted, which is the only quoting Steam reads. Everything but
/// letters, digits and `-._~` is encoded, so no argument can end the segment.
pub fn url_segment(args: &[String]) -> String {
    let line = args
        .iter()
        .map(|word| {
            if word.is_empty() || word.contains(|c: char| c.is_whitespace() || c == '"') {
                format!("\"{}\"", word.replace('"', "\\\""))
            } else {
                word.clone()
            }
        })
        .collect::<Vec<_>>()
        .join(" ");
    let mut out = String::with_capacity(line.len());
    for byte in line.bytes() {
        if byte.is_ascii_alphanumeric() || b"-._~".contains(&byte) {
            out.push(char::from(byte));
        } else {
            out.push_str(&format!("%{byte:02X}"));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn segment(args: &[&str]) -> String {
        url_segment(&args.iter().map(|a| a.to_string()).collect::<Vec<_>>())
    }

    #[test]
    fn a_segment_encodes_everything_that_could_end_it_or_be_read_as_url_syntax() {
        assert_eq!(segment(&["-windowed"]), "-windowed");
        assert_eq!(
            segment(&["+map", "a/b?c#d&e%"]),
            "%2Bmap%20a%2Fb%3Fc%23d%26e%25"
        );
        assert_eq!(segment(&["é"]), "%C3%A9");
    }

    #[test]
    fn a_word_with_a_space_or_a_quote_and_an_empty_one_are_double_quoted() {
        assert_eq!(
            segment(&["-name", "two words"]),
            "-name%20%22two%20words%22"
        );
        assert_eq!(segment(&["a\"b"]), "%22a%5C%22b%22");
        assert_eq!(segment(&["-x", ""]), "-x%20%22%22");
    }
}
