//! The one-shot gogdl output parsers: what the TypeScript did with a finished command's stdout, as pure functions
//! (Phase 92, D-13, T-92-63). They log nothing, read no file and keep no state; the flows that call them (92-15, 92-17,
//! 92-19, 92-22, 92-23) own the logging, and what they may log is a length.
//!
//! - [`json_parse`]: `JSON.parse(text)` with JavaScript's key order and duplicate-key rule (through
//!   [`JsValue`]). Its failure ([`JsonFailure`]) is the text's UTF-16 length and nothing else: the text may be a token
//!   exchange, and the TS logged `stdoutLength` for the same reason (user.ts 195-203).
//! - [`credentials`]: `gogdl auth` stdout (user.ts 374-380): `JSON.parse(stdout)` with no trim, kept only when truthy.
//! - [`login`]: `gogdl auth --code` stdout (user.ts 165-186): `JSON.parse(stdout.trim())`, refused when `data?.error` is
//!   truthy.
//! - [`import_data`]: `gogdl import` stdout (library.ts 175): `JSON.parse(res.stdout)`.
//! - [`install_info`]: `gogdl info` stdout (library.ts 882-933): empty is no output, otherwise `JSON.parse(res.stdout)`.
//! - [`stored_timestamp`]: `gogdl save-sync` stdout (games.ts 1166-1172): any non-empty stdout, trimmed, is the next
//!   timestamp (Pitfall 6: a failed run's stdout is stored too, and so is a stdout of only white space).
//! - [`launch_command`]: the `Launch command: ` line of `gogdl launch`. The TS never read it; it is the one parser here
//!   with no TS line, added for the launch capture (92-24's launch logging).
//!
//! `JSON.parse` is `serde_json` here, which differs from V8 in three places, none of which a gogdl or GOG answer holds:
//! a lone surrogate escape (`"\ud800"`: V8 keeps the unpaired code unit, serde_json refuses it); a number outside the
//! `f64` range (`1e400`: V8 answers `Infinity`, serde_json refuses it); and nesting deeper than 128 (V8 has no such
//! limit). Each is a [`JsonFailure`] here where V8 would have parsed; `tests` pin all three. The lone surrogate is the
//! one a real answer could in principle carry (a JSON string a Python `json.dumps` wrote from a lone surrogate).

use gamelib_knownfix::jsvalue::JsValue;

use super::js;

/// A text that is not JSON, as the one thing the TS logged about it: its length in UTF-16 code units
/// (`String.prototype.length`). Never the text, never the parse error (which carries a position in the text).
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct JsonFailure {
    pub utf16_len: usize,
}

impl std::fmt::Debug for JsonFailure {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "JsonFailure(length {})", self.utf16_len)
    }
}

/// `text.length`.
fn utf16_len(text: &str) -> usize {
    text.encode_utf16().count()
}

/// `JSON.parse(text)`. JSON white space is only space, tab, line feed and carriage return: a BOM or a no-break space
/// around the text is a failure, as in JS (callers that trim first, [`login`], use JS `trim`, which removes both).
pub fn json_parse(text: &str) -> Result<JsValue, JsonFailure> {
    JsValue::parse(text).map_err(|_| JsonFailure {
        utf16_len: utf16_len(text),
    })
}

/// JS truthiness of a parsed value: `null`, `false`, `0` and `""` are falsy, every array and object is truthy.
pub fn is_truthy(value: &JsValue) -> bool {
    match value {
        JsValue::Null => false,
        JsValue::Bool(b) => *b,
        JsValue::Number(n) => n.as_f64().is_some_and(|f| f != 0.0 && !f.is_nan()),
        JsValue::String(s) => !s.is_empty(),
        JsValue::Array(_) | JsValue::Object(_) => true,
    }
}

/// `value?.key` of a parsed value: `None` for a missing key or a value that is not an object (a string, number or
/// array has no such property). `null` answers `None` too, which is what `?.` does.
pub fn property<'a>(value: &'a JsValue, key: &str) -> Option<&'a JsValue> {
    match value {
        JsValue::Object(entries) => entries.iter().find(|(k, _)| k == key).map(|(_, v)| v),
        _ => None,
    }
}

/// What `gogdl auth` printed, kept only for what it is: a token exchange object. `Debug` is `<redacted>`.
#[derive(Clone, PartialEq)]
pub struct Credentials(JsValue);

impl Credentials {
    /// `if (credentials)`: `null` (the answer when the stored session is gone) is not credentials.
    pub fn is_truthy(&self) -> bool {
        is_truthy(&self.0)
    }

    /// A string field of the object (`access_token`, `refresh_token`, `user_id`, ...), for the flows that need one.
    /// Never log what this returns.
    pub fn text_field(&self, key: &str) -> Option<&str> {
        match property(&self.0, key) {
            Some(JsValue::String(s)) => Some(s),
            _ => None,
        }
    }

    /// A number field (`expires_in`, `loginTime`).
    pub fn number_field(&self, key: &str) -> Option<f64> {
        match property(&self.0, key) {
            Some(JsValue::Number(n)) => n.as_f64(),
            _ => None,
        }
    }
}

impl std::fmt::Debug for Credentials {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("<redacted>")
    }
}

/// `JSON.parse(stdout)` of `gogdl auth` (user.ts 374-380): no trim. `Ok` may hold a falsy value; the caller keeps it
/// only when [`Credentials::is_truthy`].
pub fn credentials(stdout: &str) -> Result<Credentials, JsonFailure> {
    json_parse(stdout).map(Credentials)
}

/// What the `gogdl auth --code` exchange answered.
#[derive(Debug, Clone, PartialEq)]
pub enum Login {
    /// Parsed, and `data?.error` is falsy (a `null` answer counts: the TS read `null?.error` as `undefined`).
    Accepted(Credentials),
    /// Parsed, and `data?.error` is truthy: gogdl refused the code.
    GogdlError,
    /// Not JSON; only the trimmed text's length is kept (`stdoutLength`).
    Unparsed(JsonFailure),
}

/// `JSON.parse(stdout.trim())` then `data?.error` (user.ts 180-186), the trim being JS `trim`.
pub fn login(stdout: &str) -> Login {
    let trimmed = js::trim(stdout);
    match json_parse(trimmed) {
        Err(failure) => Login::Unparsed(failure),
        Ok(data) => {
            if property(&data, "error").is_some_and(is_truthy) {
                Login::GogdlError
            } else {
                Login::Accepted(Credentials(data))
            }
        }
    }
}

/// `gogdl import` stdout: the data gogdl read from an installed game's info file.
#[derive(Debug, Clone, PartialEq)]
pub struct ImportData(JsValue);

/// A property read of `null`: the TS `null.buildId` throws a `TypeError` inside the same `try`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ReadOfNull;

impl ImportData {
    /// `importData.<key>`: `Ok(None)` is `undefined`; reading a property of `null` is the throw.
    pub fn field(&self, key: &str) -> Result<Option<&JsValue>, ReadOfNull> {
        if self.0 == JsValue::Null {
            return Err(ReadOfNull);
        }
        Ok(property(&self.0, key))
    }

    /// `String(data.appName)` (games.ts 301, the identity check before an import is accepted): JS `String()` of
    /// whatever JSON the field holds, `undefined` and `null` by name, an array as its elements joined by commas.
    pub fn app_name_text(&self) -> Result<String, ReadOfNull> {
        Ok(match self.field("appName")? {
            None => "undefined".to_string(),
            Some(value) => js_string(value),
        })
    }

    /// `importData.buildId` when truthy (the TS tested it before searching the builds).
    pub fn build_id(&self) -> Result<Option<&JsValue>, ReadOfNull> {
        Ok(self.field("buildId")?.filter(|v| is_truthy(v)))
    }
}

/// JS `String(value)` of a parsed JSON value (arrays join their elements with a comma, `null` and `undefined` elements
/// as the empty text, an object as `[object Object]`).
fn js_string(value: &JsValue) -> String {
    match value {
        JsValue::Null => "null".to_string(),
        JsValue::Bool(b) => b.to_string(),
        JsValue::Number(n) => n.as_f64().map_or_else(|| n.to_string(), js::number_text),
        JsValue::String(s) => s.clone(),
        JsValue::Array(items) => items
            .iter()
            .map(|item| match item {
                JsValue::Null => String::new(),
                other => js_string(other),
            })
            .collect::<Vec<_>>()
            .join(","),
        JsValue::Object(_) => "[object Object]".to_string(),
    }
}

/// `JSON.parse(res.stdout)` of `gogdl import` (library.ts 175): no trim.
pub fn import_data(stdout: &str) -> Result<ImportData, JsonFailure> {
    json_parse(stdout).map(ImportData)
}

/// What `gogdl info` printed.
#[derive(Debug, Clone, PartialEq)]
pub enum InstallInfo {
    /// Empty stdout: the TS answered nothing (`!res.stdout`), after one look at stderr for the content-system line.
    NoOutput,
    /// The JSON object (or whatever JSON the text held).
    Parsed(JsValue),
    Unparsed(JsonFailure),
}

/// library.ts 882-933: empty stdout is [`InstallInfo::NoOutput`], otherwise `JSON.parse(res.stdout)`.
pub fn install_info(stdout: &str) -> InstallInfo {
    if stdout.is_empty() {
        return InstallInfo::NoOutput;
    }
    match json_parse(stdout) {
        Ok(value) => InstallInfo::Parsed(value),
        Err(failure) => InstallInfo::Unparsed(failure),
    }
}

/// `if (res.stdout) syncStore.set(key, res.stdout.trim())` (games.ts 1166-1172). `None` is an empty stdout; any other
/// stdout is stored after JS `trim`, a stdout of only white space as the empty string (Pitfall 6 parity).
pub fn stored_timestamp(stdout: &str) -> Option<String> {
    (!stdout.is_empty()).then(|| js::trim(stdout).to_string())
}

/// The text after `Launch command: ` on the first line that starts with it (`\n` or `\r\n` ended), the Python list
/// gogdl prints for the command it is about to run.
pub fn launch_command(text: &str) -> Option<&str> {
    const PREFIX: &str = "Launch command: ";
    text.split('\n').find_map(|line| {
        let line = line.strip_suffix('\r').unwrap_or(line);
        line.strip_prefix(PREFIX)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parsed(text: &str) -> JsValue {
        json_parse(text).unwrap_or_else(|f| panic!("{text:?} did not parse: {f:?}"))
    }

    #[test]
    fn json_parse_follows_js_over_the_awkward_vectors() {
        assert_eq!(parsed("null"), JsValue::Null);
        assert!(!is_truthy(&parsed("null")));
        assert!(!is_truthy(&parsed("0")));
        assert!(!is_truthy(&parsed("-0")));
        assert!(!is_truthy(&parsed("\"\"")));
        assert!(!is_truthy(&parsed("false")));
        assert!(is_truthy(&parsed("[]")), "an empty array is truthy");
        assert!(is_truthy(&parsed("{}")), "an empty object is truthy");
        assert!(is_truthy(&parsed("\"0\"")));
        assert!(is_truthy(&parsed("1e-9")));
        // JSON white space only: a BOM or a no-break space is a failure, as in V8.
        assert!(json_parse("\u{FEFF}{}").is_err());
        assert!(json_parse("\u{A0}{}").is_err());
        assert!(json_parse(" \t\r\n{} \n").is_ok());
        assert!(json_parse("").is_err());
        assert!(json_parse("{}x").is_err());
        // A duplicate key keeps its first place and its last value.
        match parsed("{\"a\":1,\"b\":2,\"a\":3}") {
            JsValue::Object(entries) => {
                let keys: Vec<&str> = entries.iter().map(|(k, _)| k.as_str()).collect();
                assert_eq!(keys, ["a", "b"]);
                assert_eq!(entries[0].1.to_value(), serde_json::json!(3));
            }
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn a_failure_is_the_utf16_length_and_nothing_else() {
        // One astral character is two code units; the text is not JSON.
        let failure = json_parse("\u{1F600}x").unwrap_err();
        assert_eq!(failure.utf16_len, 3);
        assert_eq!(format!("{failure:?}"), "JsonFailure(length 3)");
        let secret = json_parse("secret-token not json").unwrap_err();
        assert!(!format!("{secret:?}").contains("secret"));
        assert_eq!(secret.utf16_len, "secret-token not json".len());
    }

    #[test]
    fn the_known_differences_from_v8_are_failures_here() {
        // V8 keeps a lone surrogate escape as an unpaired code unit.
        assert!(json_parse("\"\\ud800\"").is_err());
        assert!(json_parse("\"\\ud83d\\ude00\"").is_ok(), "a pair is fine");
        // V8 reads a number past the f64 range as Infinity.
        assert!(json_parse("1e400").is_err());
        // V8 has no nesting limit; serde_json stops at 128.
        let deep = format!("{}{}", "[".repeat(200), "]".repeat(200));
        assert!(json_parse(&deep).is_err());
    }

    #[test]
    fn credentials_do_not_trim_and_never_print() {
        let cached = credentials("{\"access_token\": \"tok-1\", \"expires_in\": 3600}\n").unwrap();
        assert!(cached.is_truthy());
        assert_eq!(cached.text_field("access_token"), Some("tok-1"));
        assert_eq!(cached.number_field("expires_in"), Some(3600.0));
        assert_eq!(cached.text_field("expires_in"), None);
        assert_eq!(format!("{cached:?}"), "<redacted>");
        let expired = credentials("null\n").unwrap();
        assert!(!expired.is_truthy());
        // `JSON.parse` of a text with only a BOM before the object fails: the TS did not trim here.
        assert!(credentials("\u{FEFF}{}").is_err());
        assert!(credentials("").is_err());
    }

    #[test]
    fn login_trims_like_js_and_reads_exact_error() {
        assert!(matches!(
            login("{\"access_token\":\"t\"}\n"),
            Login::Accepted(_)
        ));
        // The JS trim removes a BOM and a no-break space.
        assert!(matches!(login("\u{FEFF}\u{A0}{}\n"), Login::Accepted(_)));
        assert_eq!(login("{\"error\":true}"), Login::GogdlError);
        assert_eq!(login("{\"error\":\"invalid_grant\"}"), Login::GogdlError);
        assert_eq!(login("{\"error\":1}"), Login::GogdlError);
        assert!(matches!(login("{\"error\":0}"), Login::Accepted(_)));
        assert!(matches!(login("{\"error\":\"\"}"), Login::Accepted(_)));
        assert!(matches!(login("{\"error\":null}"), Login::Accepted(_)));
        assert!(matches!(login("{\"error\":false}"), Login::Accepted(_)));
        assert!(matches!(login("{\"error\":[]}"), Login::GogdlError));
        // `null?.error` and `[].error` are `undefined`: accepted, as the TS did.
        assert!(matches!(login("null"), Login::Accepted(_)));
        assert!(matches!(login("[]"), Login::Accepted(_)));
        assert!(matches!(login("0"), Login::Accepted(_)));
        match login("  not json at all  ") {
            Login::Unparsed(f) => assert_eq!(f.utf16_len, "not json at all".len()),
            other => panic!("{other:?}"),
        }
        assert_eq!(
            format!("{:?}", login("{\"access_token\":\"tok-2\"}")),
            "Accepted(<redacted>)"
        );
    }

    #[test]
    fn import_data_reads_the_build_and_throws_on_null() {
        let data = import_data("{\"appName\":\"7\",\"buildId\":\"123\"}").unwrap();
        assert_eq!(
            data.build_id().unwrap().map(JsValue::to_value),
            Some(serde_json::json!("123"))
        );
        let none = import_data("{\"appName\":\"7\",\"buildId\":\"\"}").unwrap();
        assert_eq!(
            none.build_id(),
            Ok(None),
            "an empty build id is not searched for"
        );
        assert_eq!(import_data("{}").unwrap().build_id(), Ok(None));
        assert_eq!(import_data("5").unwrap().build_id(), Ok(None));
        assert_eq!(import_data("null").unwrap().build_id(), Err(ReadOfNull));
        assert!(import_data("").is_err());
    }

    #[test]
    fn the_import_identity_check_reads_string_of_the_app_name() {
        let name = |text: &str| import_data(text).unwrap().app_name_text();
        assert_eq!(
            name("{\"appName\":\"1769415595\"}").as_deref(),
            Ok("1769415595")
        );
        assert_eq!(
            name("{\"appName\":1769415595}").as_deref(),
            Ok("1769415595")
        );
        assert_eq!(name("{\"appName\":1e21}").as_deref(), Ok("1e+21"));
        assert_eq!(name("{}").as_deref(), Ok("undefined"));
        assert_eq!(name("{\"appName\":null}").as_deref(), Ok("null"));
        assert_eq!(name("{\"appName\":true}").as_deref(), Ok("true"));
        assert_eq!(name("{\"appName\":[1,null,\"a\"]}").as_deref(), Ok("1,,a"));
        assert_eq!(name("{\"appName\":{}}").as_deref(), Ok("[object Object]"));
        assert_eq!(name("null"), Err(ReadOfNull));
    }

    #[test]
    fn install_info_tells_no_output_from_json_from_junk() {
        assert_eq!(install_info(""), InstallInfo::NoOutput);
        assert!(matches!(
            install_info("{\"size\":{}}\n"),
            InstallInfo::Parsed(_)
        ));
        assert!(matches!(
            install_info("null"),
            InstallInfo::Parsed(JsValue::Null)
        ));
        assert_eq!(
            install_info("\n"),
            InstallInfo::Unparsed(JsonFailure { utf16_len: 1 })
        );
        match install_info("Traceback...") {
            InstallInfo::Unparsed(f) => assert_eq!(f.utf16_len, 12),
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn stored_timestamp_trims_any_non_empty_stdout() {
        assert_eq!(stored_timestamp(""), None);
        assert_eq!(
            stored_timestamp("1767225600.000000\n").as_deref(),
            Some("1767225600.000000")
        );
        assert_eq!(
            stored_timestamp("\n").as_deref(),
            Some(""),
            "Pitfall 6 parity"
        );
        assert_eq!(stored_timestamp("\u{A0}12\u{FEFF}").as_deref(), Some("12"));
        assert_eq!(
            stored_timestamp("Traceback (most recent call last)\n").as_deref(),
            Some("Traceback (most recent call last)"),
            "a failed run's stdout is stored too"
        );
    }

    #[test]
    fn launch_command_is_the_rest_of_its_line() {
        assert_eq!(
            launch_command("noise\nLaunch command: ['/g/Quest.app/Contents/MacOS/Quest']\n"),
            Some("['/g/Quest.app/Contents/MacOS/Quest']")
        );
        assert_eq!(
            launch_command("Launch command: ['a']\r\nmore\r\n"),
            Some("['a']")
        );
        assert_eq!(launch_command("x Launch command: ['a']\n"), None);
        assert_eq!(launch_command("Launch command:['a']\n"), None);
        assert_eq!(launch_command(""), None);
    }
}
