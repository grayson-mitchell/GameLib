//! Readers over legendary's own on-disk state, and what this crate changes there: it writes the third-party list
//! ([`third_party`]) and, under legendary's lock, `installed.json` ([`installed`]), and it deletes the resume and repair
//! files a run left behind ([`resume`]). Each reader is a
//! function over the paths of [`crate::ctx::LegendaryPaths`]; the library module ([`crate::library`]) puts what
//! they read into the in-memory state.
//!
//! The documents are read as the store crate's ordered [`Json`], not as typed structs: the TypeScript copies
//! parsed JSON into the `LegendaryGameInfo` the renderer reads, so a key keeps its place and a number keeps its
//! JavaScript text, and a value of another JSON type than the TS declares is handled the way JavaScript handles
//! it (a property read of `undefined` or `null` is an exception, a read of anything else is `undefined`). The
//! helpers below are those few JavaScript semantics, so the modules read like the TS they port.

pub mod assets;
pub mod installed;
pub mod metadata;
pub mod resume;
pub mod third_party;
pub mod user;

use std::path::Path;

use gamelib_store::json::{self, Json};

/// A JavaScript exception the TypeScript let escape (a property read of `undefined`, a call of something that is
/// not a function). It carries no JS engine text: that wording belongs to the engine, and a fixed text is what
/// reaches a log or a caller (Prohibition 1, recorded in `golden/library/deltas.json`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Thrown;

/// How reading a legendary file failed, as the fixed category a log line carries where the TypeScript logged the
/// JavaScript error object (`Error: ENOENT ...`, `SyntaxError: ...`, `TypeError: ...`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Failure {
    /// The file could not be read (absent, a directory, a permission error).
    Unreadable,
    /// The text is not JSON.
    InvalidJson,
    /// The JSON is not the shape the reader needs (a `TypeError` in the TS).
    UnexpectedShape,
}

impl Failure {
    /// The category a log line carries.
    pub fn as_str(self) -> &'static str {
        match self {
            Failure::Unreadable => "unreadable",
            Failure::InvalidJson => "invalid-json",
            Failure::UnexpectedShape => "unexpected-shape",
        }
    }
}

/// `readFileSync(path, 'utf-8')` then `JSON.parse`: invalid UTF-8 is replaced like Node does, and a BOM is not
/// stripped (so `JSON.parse` rejects it, as it does there).
pub fn read_json(path: &Path) -> Result<Json, Failure> {
    let bytes = std::fs::read(path).map_err(|_| Failure::Unreadable)?;
    let text = String::from_utf8_lossy(&bytes);
    json::parse(text.as_bytes()).map_err(|_| Failure::InvalidJson)
}

/// Whether an app name may become part of a file name under the metadata folder. The TS `LegendaryAppName` is a
/// bare `z.string()`, so any text reaches `join(metadata, name + '.json')`; a separator or a NUL would leave the
/// folder (T-91-27), so such a name is never a path here.
pub fn is_safe_app_name(name: &str) -> bool {
    !name.contains(['/', '\\', '\0'])
}

/// JavaScript truthiness of a value that may be `undefined` (`None`).
pub fn is_truthy(value: Option<&Json>) -> bool {
    match value {
        None | Some(Json::Null) => false,
        Some(Json::Bool(b)) => *b,
        Some(number @ Json::Num(_)) => {
            let n = number.as_f64().unwrap_or(0.0);
            n != 0.0 && !n.is_nan()
        }
        Some(Json::Str(s)) => !s.is_empty(),
        Some(Json::Arr(_) | Json::Obj(_)) => true,
    }
}

/// `value ?? fallback`'s test: `undefined` and `null` are nullish.
pub fn non_nullish(value: Option<&Json>) -> Option<&Json> {
    match value {
        None | Some(Json::Null) => None,
        other => other,
    }
}

/// `value.key`: an exception when `value` is `undefined` or `null`, `undefined` (`None`) for a key a value does
/// not have, which for a primitive or an array is every key this crate reads.
pub fn member<'a>(value: Option<&'a Json>, key: &str) -> Result<Option<&'a Json>, Thrown> {
    match value {
        None | Some(Json::Null) => Err(Thrown),
        Some(Json::Obj(fields)) => Ok(fields.get(key)),
        Some(_) => Ok(None),
    }
}

/// `value?.key`: `undefined` when `value` is nullish.
pub fn opt_member<'a>(value: Option<&'a Json>, key: &str) -> Option<&'a Json> {
    match value {
        Some(Json::Obj(fields)) => fields.get(key),
        _ => None,
    }
}

/// `a || b`: the first value that is truthy.
pub fn first_truthy<'a>(candidates: &[Option<&'a Json>]) -> Option<&'a Json> {
    candidates.iter().copied().find(|c| is_truthy(*c)).flatten()
}

/// `value === 'text'`.
pub fn is_str(value: Option<&Json>, text: &str) -> bool {
    matches!(value, Some(Json::Str(s)) if s == text)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(text: &str) -> Json {
        json::parse(text.as_bytes()).unwrap()
    }

    #[test]
    fn truthiness_follows_javascript() {
        for (text, want) in [
            ("null", false),
            ("false", false),
            ("true", true),
            ("0", false),
            ("-0.0", false),
            ("1", true),
            ("\"\"", false),
            ("\"0\"", true),
            ("[]", true),
            ("{}", true),
        ] {
            assert_eq!(is_truthy(Some(&parse(text))), want, "{text}");
        }
        assert!(!is_truthy(None));
    }

    #[test]
    fn a_member_of_nullish_is_an_exception_and_of_a_primitive_is_undefined() {
        let obj = parse(r#"{"a": 1}"#);
        assert_eq!(
            member(Some(&obj), "a").unwrap().map(Json::as_f64),
            Some(Some(1.0))
        );
        assert_eq!(member(Some(&obj), "b"), Ok(None));
        assert_eq!(member(Some(&parse("5")), "a"), Ok(None));
        assert_eq!(member(Some(&parse("null")), "a"), Err(Thrown));
        assert_eq!(member(None, "a"), Err(Thrown));
        assert_eq!(opt_member(Some(&parse("null")), "a"), None);
        assert_eq!(opt_member(None, "a"), None);
    }

    #[test]
    fn an_app_name_with_a_separator_is_not_a_file_name() {
        assert!(is_safe_app_name("Fortnite"));
        assert!(is_safe_app_name("dotted.app.name"));
        assert!(is_safe_app_name(""));
        for bad in ["../x", "a/b", "a\\b", "a\0b", "/abs"] {
            assert!(!is_safe_app_name(bad), "{bad:?}");
        }
    }
}
