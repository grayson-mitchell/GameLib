//! One library entry, held as ordered JSON (D-10).
//!
//! An entry is a [`Json::Obj`], never a `serde_json::Value` or a serde struct: key order is part of the
//! bytes of `steam_library.json`, and the breadcrumb keys (`steamResumePending`,
//! `steamResumeTargetSteamappsDir`, `steamResumeInstalldir`, `steamResumeInstalledAtStart`) are not in
//! alphabetical order.

use gamelib_store::json::Json;
use gamelib_store::migrate::strip::{strip, StripOptions};
use gamelib_store::schema::schemas;

/// The longest string an entry holds, in code points. The entry schema's `str()` is
/// `z.string().max(4096)` on zod 4, which counts code points, not UTF-16 units: a path of 4097 units
/// that ends in one surrogate pair is 4096 code points and is kept (golden
/// `persist--string-surrogate-pair-at-bound`).
pub const STRING_MAX_CODE_POINTS: usize = 4096;

/// The entry's appId (`app_name`), when it has one.
pub fn app_id_of(entry: &Json) -> Option<&str> {
    entry.get("app_name").and_then(Json::as_str)
}

/// `s` cut to at most `max` code points, at a char boundary, and whether it was cut.
pub fn clamp_code_points(s: &str, max: usize) -> (String, bool) {
    // A string of at most `max` bytes has at most `max` code points.
    if s.len() <= max {
        return (s.to_string(), false);
    }
    match s.char_indices().nth(max) {
        Some((cut, _)) => (s[..cut].to_string(), true),
        None => (s.to_string(), false),
    }
}

/// Truncates every string in `value` that is over [`STRING_MAX_CODE_POINTS`], in place (D-08: a corrupt
/// ACF must still move install state, so an over-bound string is cut, never rejected). Returns the names
/// of the object keys whose strings were cut, each once, in the order met. Names only: never a value.
pub fn clamp_entry(value: &mut Json) -> Vec<String> {
    let mut cut = Vec::new();
    clamp_walk(value, "", &mut cut);
    cut
}

fn clamp_walk(value: &mut Json, key: &str, cut: &mut Vec<String>) {
    match value {
        Json::Str(s) => {
            let (clamped, was_cut) = clamp_code_points(s, STRING_MAX_CODE_POINTS);
            if was_cut {
                *s = clamped;
                if !cut.iter().any(|k| k == key) {
                    cut.push(key.to_string());
                }
            }
        }
        Json::Arr(items) => {
            for item in items {
                clamp_walk(item, key, cut);
            }
        }
        Json::Obj(obj) => {
            let keys: Vec<String> = obj.iter().map(|(k, _)| k.clone()).collect();
            for k in keys {
                if let Some(child) = obj.get_mut(&k) {
                    clamp_walk(child, &k, cut);
                }
            }
        }
        _ => {}
    }
}

/// What a Refresh does to an entry before it stores it: undeclared keys, rejected nulls and optional
/// members the entry schema still rejects go (the TS `strip` over the steam GameInfo schema). The
/// install, resume and mac_arch ops do not strip; only a Refresh does, so a persisted entry can carry
/// what a Refresh would drop until the next Refresh (a recorded TS quirk).
pub fn strip_invalid_optional(entry: &Json) -> Json {
    const ITEM: StripOptions = StripOptions {
        drop_invalid_optional: true,
        drop_invalid_elements: false,
    };
    match schemas().game_info.for_runner("steam") {
        Some(node) => strip(node, entry, ITEM),
        None => entry.clone(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_string_at_the_bound_is_kept_and_one_over_is_cut() {
        let at = "a".repeat(STRING_MAX_CODE_POINTS);
        assert_eq!(clamp_code_points(&at, STRING_MAX_CODE_POINTS), (at, false));
        let over = "a".repeat(STRING_MAX_CODE_POINTS + 1);
        let (cut, was_cut) = clamp_code_points(&over, STRING_MAX_CODE_POINTS);
        assert!(was_cut);
        assert_eq!(cut.chars().count(), STRING_MAX_CODE_POINTS);
    }

    #[test]
    fn the_bound_counts_code_points_not_utf16_units() {
        // 4095 ASCII + one 4-byte, two-unit code point = 4096 code points, 4097 UTF-16 units: kept.
        let at = format!("{}\u{1F3AE}", "a".repeat(STRING_MAX_CODE_POINTS - 1));
        assert_eq!(at.encode_utf16().count(), STRING_MAX_CODE_POINTS + 1);
        assert_eq!(clamp_code_points(&at, STRING_MAX_CODE_POINTS), (at, false));
        // One more code point: cut back to 4096 code points, never inside the pair.
        let over = format!("{}\u{1F3AE}a", "a".repeat(STRING_MAX_CODE_POINTS - 1));
        let (cut, was_cut) = clamp_code_points(&over, STRING_MAX_CODE_POINTS);
        assert!(was_cut);
        assert_eq!(cut.chars().count(), STRING_MAX_CODE_POINTS);
        assert!(cut.ends_with('\u{1F3AE}'));
    }

    #[test]
    fn a_cut_lands_on_a_char_boundary_for_multibyte_text() {
        let over = "é".repeat(STRING_MAX_CODE_POINTS + 7);
        let (cut, was_cut) = clamp_code_points(&over, STRING_MAX_CODE_POINTS);
        assert!(was_cut);
        assert_eq!(cut.chars().count(), STRING_MAX_CODE_POINTS);
    }

    #[test]
    fn clamp_entry_names_each_field_once_and_leaves_the_rest() {
        let mut value = gamelib_store::json::parse(
            format!(
                r#"{{"title":"ok","install":{{"install_path":"{p}","other":"{p}"}},"list":["{p}","{p}"]}}"#,
                p = "a".repeat(STRING_MAX_CODE_POINTS + 1)
            )
            .as_bytes(),
        )
        .unwrap();
        let cut = clamp_entry(&mut value);
        assert_eq!(cut, vec!["install_path", "other", "list"]);
        assert_eq!(value.get("title").and_then(Json::as_str), Some("ok"));
        let path = value
            .get("install")
            .and_then(|i| i.get("install_path"))
            .and_then(Json::as_str)
            .unwrap();
        assert_eq!(path.chars().count(), STRING_MAX_CODE_POINTS);
    }
}
