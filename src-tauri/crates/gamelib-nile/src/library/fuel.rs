//! `NileLibraryManager.fetchFuelJSON` (library.ts 168-193), 92.2-17, D-13: a game's `fuel.json`, read leniently.
//!
//! The file is the publisher's own, and publishers write comments and trailing commas, so it is parsed as JSON5 (the TS used
//! `JSON5.parse`; the `json5` crate is the Rust twin, audited in 92.2-RESEARCH). A file that is missing is `None` without a
//! word; one that cannot be read or parsed is `None` with one logged line and never a panic (T-92.2-38). The file ships inside
//! the downloaded game, so it is bounded before either parser runs: at most [`MAX_FUEL_BYTES`], nested at most
//! [`MAX_FUEL_DEPTH`] deep (the JSON5 fallback has no recursion limit of its own; 92.2 review WR-04).
//!
//! **Delta `nile-fuel-json-read-error-has-no-parser-text`.** The TS logged the JavaScript parser's text after the path
//! (`SyntaxError: JSON5: invalid end of input at 1:25`), which quotes position and sometimes content of a file the
//! publisher wrote. Rust logs the path and the fixed words `invalid JSON5` (`unreadable` for a file the OS refused). Differs
//! on `fuel-json-bad--*` in that one log line only.

use std::path::PathBuf;

use gamelib_log::Level;
use gamelib_store::json::Json;
use serde_json::Value;

use super::load::get_game_info;
use super::log;
use crate::ctx::NileCtx;

/// `fetchFuelJSON(appName, installedPath?)`: the parsed `fuel.json`, or `None`.
pub fn fetch_fuel_json(
    ctx: &NileCtx,
    app_name: &str,
    installed_path: Option<&str>,
) -> Option<Value> {
    fetch_fuel_json_ordered(ctx, app_name, installed_path).map(|fuel| fuel.to_value())
}

/// [`fetch_fuel_json`] with the file's key order kept (an object of `Json` is in document order, a `serde_json` one is
/// sorted): the setup logs `PostInstall:` as `JSON.stringify(entry, null, 2)` does, `Command` before `Args`.
pub fn fetch_fuel_json_ordered(
    ctx: &NileCtx,
    app_name: &str,
    installed_path: Option<&str>,
) -> Option<Json> {
    let game = get_game_info(ctx, app_name, false);
    // `installedPath ?? game?.install.install_path`: an explicit empty path is still a path, and is then no path at all.
    let base_path = match installed_path {
        Some(path) => Some(path.to_string()),
        None => game
            .as_ref()
            .and_then(|game| game.get("install"))
            .and_then(|install| install.get("install_path"))
            .and_then(|path| path.as_str())
            .map(str::to_string),
    };
    let Some(base_path) = base_path.filter(|path| !path.is_empty()) else {
        log(
            ctx,
            Level::Error,
            &format!("Could not find install path for {app_name}"),
        );
        return None;
    };

    let fuel_path = PathBuf::from(base_path).join("fuel.json");
    let shown = fuel_path.to_string_lossy().into_owned();
    log(ctx, Level::Debug, &format!("fuel.json path: {shown}"));
    if !fuel_path.exists() {
        return None;
    }
    let bytes = match read_bounded(&fuel_path) {
        Ok(bytes) => bytes,
        Err(word) => {
            log(
                ctx,
                Level::Error,
                &format!("Could not read {shown}: {word}"),
            );
            return None;
        }
    };
    let text = String::from_utf8_lossy(&bytes);
    match parse_fuel(&text) {
        Some(fuel) => Some(fuel),
        None => {
            log(
                ctx,
                Level::Error,
                &format!("Could not read {shown}: invalid JSON5"),
            );
            None
        }
    }
}

/// The program `nile launch` starts: `fuel.json`'s `Main.Command` in the game's folder. Logs nothing: it only decides
/// whether a Windows launch keeps its console window, and `None` is an answer.
pub(crate) fn launch_program(ctx: &NileCtx, app_name: &str) -> Option<PathBuf> {
    let install_path = ctx
        .library()
        .lock()
        .library
        .get(app_name)?
        .get("install")?
        .get("install_path")?
        .as_str()
        .filter(|path| !path.is_empty())
        .map(PathBuf::from)?;
    let bytes = read_bounded(&install_path.join("fuel.json")).ok()?;
    let fuel = parse_fuel(&String::from_utf8_lossy(&bytes))?;
    let command = fuel.get("Main")?.get("Command")?.as_str()?;
    Some(install_path.join(command))
}

/// The largest `fuel.json` read. A publisher's file is a few KiB; anything past this is refused unread.
pub const MAX_FUEL_BYTES: u64 = 4 * 1024 * 1024;

/// The deepest nesting of objects and arrays a `fuel.json` may have: `serde_json`'s own recursion limit. The JSON5 fallback has
/// none, and a file nested a few thousand levels deep would overflow the worker's stack, which aborts the whole process and
/// cannot be caught (92.2 review WR-04), so a deeper file is refused before either parser sees it.
pub const MAX_FUEL_DEPTH: usize = 128;

/// The file's bytes, at most [`MAX_FUEL_BYTES`]; the fixed word of the log line otherwise.
fn read_bounded(path: &std::path::Path) -> Result<Vec<u8>, &'static str> {
    use std::io::Read;
    let file = std::fs::File::open(path).map_err(|_| "unreadable")?;
    let mut bytes = Vec::new();
    file.take(MAX_FUEL_BYTES + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| "unreadable")?;
    if bytes.len() as u64 > MAX_FUEL_BYTES {
        return Err("too large");
    }
    Ok(bytes)
}

/// The text as JSON (key order kept) or, failing that, JSON5; `None` when it is neither, or nests deeper than
/// [`MAX_FUEL_DEPTH`].
pub(crate) fn parse_fuel(text: &str) -> Option<Json> {
    if nesting_depth(text) > MAX_FUEL_DEPTH {
        return None;
    }
    // Plain JSON keeps its key order (the `json5` crate hands objects back sorted); a file with comments or trailing commas
    // is read by `json5`, whose key order is not the document's (delta `nile-fuel-json5-key-order-is-sorted`: it shows only
    // in the order of the keys of a `PostInstall:` debug line).
    gamelib_store::json::parse(text.as_bytes())
        .ok()
        .or_else(|| json5::from_str::<Json>(text).ok())
}

/// The deepest `{` / `[` nesting of a JSON5 text, not counting brackets inside strings (either quote, with escapes) or
/// comments. An unclosed string or comment ends the scan; the parsers then refuse the text.
pub(crate) fn nesting_depth(text: &str) -> usize {
    let bytes = text.as_bytes();
    let (mut depth, mut deepest, mut at) = (0usize, 0usize, 0usize);
    while at < bytes.len() {
        match bytes[at] {
            b'{' | b'[' => {
                depth += 1;
                deepest = deepest.max(depth);
            }
            b'}' | b']' => depth = depth.saturating_sub(1),
            quote @ (b'"' | b'\'') => {
                at += 1;
                while at < bytes.len() && bytes[at] != quote {
                    at += if bytes[at] == b'\\' { 2 } else { 1 };
                }
            }
            b'/' if bytes.get(at + 1) == Some(&b'/') => {
                while at < bytes.len() && bytes[at] != b'\n' {
                    at += 1;
                }
            }
            b'/' if bytes.get(at + 1) == Some(&b'*') => {
                at += 2;
                while at < bytes.len() && !(bytes[at] == b'*' && bytes.get(at + 1) == Some(&b'/')) {
                    at += 1;
                }
                at += 1;
            }
            _ => {}
        }
        at += 1;
    }
    deepest
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_ten_thousand_deep_array_is_refused_without_recursing() {
        let deep = format!("{}{}", "[".repeat(10_000), "]".repeat(10_000));
        assert_eq!(nesting_depth(&deep), 10_000);
        assert!(parse_fuel(&deep).is_none());
        let deep_objects = format!("{}1{}", "{\"a\":".repeat(5_000), "}".repeat(5_000));
        assert!(parse_fuel(&deep_objects).is_none());
    }

    #[test]
    fn brackets_in_strings_and_comments_do_not_count() {
        let text = "// [[[[\n{ /* {{{{ */ \"a\": \"[[[\\\"[[\", 'b': '{{\\'{', \"c\": [[1]] }";
        assert_eq!(nesting_depth(text), 3);
        assert!(parse_fuel(text).is_some());
    }

    #[test]
    fn a_file_at_the_depth_limit_still_parses() {
        let at_limit = format!(
            "{}{}",
            "[".repeat(MAX_FUEL_DEPTH),
            "]".repeat(MAX_FUEL_DEPTH)
        );
        assert!(parse_fuel(&at_limit).is_some());
        let past = format!(
            "{}{}",
            "[".repeat(MAX_FUEL_DEPTH + 1),
            "]".repeat(MAX_FUEL_DEPTH + 1)
        );
        assert!(parse_fuel(&past).is_none());
    }

    #[test]
    fn a_json5_file_with_comments_and_trailing_commas_parses() {
        let text = "// c\n{ \"Main\": { \"Command\": \"a.exe\", \"Args\": [\"/q\",], }, }";
        assert!(parse_fuel(text).is_some());
    }

    #[test]
    fn an_oversized_file_is_refused_unread() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("fuel.json");
        std::fs::write(&path, vec![b' '; (MAX_FUEL_BYTES + 1) as usize]).unwrap();
        assert_eq!(read_bounded(&path), Err("too large"));
        std::fs::write(&path, b"{}").unwrap();
        assert_eq!(read_bounded(&path), Ok(b"{}".to_vec()));
    }
}
