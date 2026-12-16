//! The JSON nile prints on stdout, read the way the TypeScript read it (Phase 92.2-13): the PKCE login data
//! (`auth --login --non-interactive`, `user.ts`), the ids `list-updates --json` prints (`listUpdateableGames`) and the
//! size `install --info --json` prints (`getInstallInfo`).
//!
//! The TypeScript did `JSON.parse(stdout)` and trusted the shape. A failure here is a [`JsonFailure`], a fixed
//! description that never carries the text: the login data holds a code verifier and a serial, and no output of nile is
//! worth echoing into a log or an error.

use std::fmt;

use gamelib_store::json::Json;
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// Why a stdout was not the JSON an op reads.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum JsonFailure {
    /// The text is not JSON (the TypeScript's `JSON.parse` threw).
    NotJson,
    /// It is JSON of another shape.
    WrongShape,
}

impl JsonFailure {
    /// A fixed description; it never echoes the output.
    pub fn message(self) -> &'static str {
        match self {
            JsonFailure::NotJson => "nile's output is not JSON",
            JsonFailure::WrongShape => "nile's JSON is not the shape expected",
        }
    }
}

impl fmt::Display for JsonFailure {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.message())
    }
}

impl std::error::Error for JsonFailure {}

fn parse(stdout: &str) -> Result<Value, JsonFailure> {
    serde_json::from_str(stdout).map_err(|_| JsonFailure::NotJson)
}

/// What `nile auth --login --non-interactive` prints (`NileLoginData`): the sign-in URL and the PKCE secrets the
/// register step needs. `Debug` prints no field: the URL carries the code challenge and the rest are secrets
/// (`LogSanitizer::NileAuth` redacts the same four keys from the run's log).
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LoginData {
    pub url: String,
    pub code_verifier: String,
    pub serial: String,
    pub client_id: String,
}

impl fmt::Debug for LoginData {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("LoginData(<redacted>)")
    }
}

/// `JSON.parse(stdout)` as the login data. A missing or mistyped key is [`JsonFailure::WrongShape`]; keys nile adds
/// are ignored.
pub fn parse_login_data(stdout: &str) -> Result<LoginData, JsonFailure> {
    serde_json::from_value(parse(stdout)?).map_err(|_| JsonFailure::WrongShape)
}

/// `listUpdateableGames`' reading of `list-updates --json` stdout: no output at all is no games (nothing installed
/// prints no JSON, and `JSON.parse('')` throws), a JSON array of ids is the list (`[]` when nothing is updateable).
/// Output that is only white space is not "no output" to the TypeScript (`!output` is false for it), so it is a
/// parse failure here too.
pub fn parse_list_updates(stdout: &str) -> Result<Vec<String>, JsonFailure> {
    if stdout.is_empty() {
        return Ok(Vec::new());
    }
    match parse(stdout)? {
        Value::Array(items) => items
            .into_iter()
            .map(|item| match item {
                Value::String(id) => Ok(id),
                _ => Err(JsonFailure::WrongShape),
            })
            .collect(),
        _ => Err(JsonFailure::WrongShape),
    }
}

/// `const { download_size } = JSON.parse(stdout)` over what `install --info --json` prints (`getInstallInfo`), as the op reads
/// it: `Ok(Some(size))` for an object holding the key (the value as nile wrote it, number text kept), `Ok(None)` for one
/// without it or any other value that destructures to `undefined` (the TS carried the `undefined` on, and `JSON.stringify`
/// drops the key), `Err` for output that is not JSON or is `null` (which cannot be destructured). The op caches the size as
/// both the download and the disk size of the manifest.
pub fn parse_install_info(stdout: &str) -> Result<Option<Json>, JsonFailure> {
    match gamelib_store::json::parse(stdout.as_bytes()) {
        Ok(Json::Obj(reported)) => Ok(reported.get("download_size").cloned()),
        Ok(Json::Null) => Err(JsonFailure::WrongShape),
        Ok(_) => Ok(None),
        Err(_) => Err(JsonFailure::NotJson),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn login_data_reads_the_four_fields_and_prints_none() {
        let data = parse_login_data(
            r#"{"client_id":"c","code_verifier":"v","serial":"s","url":"u","extra":1}
"#,
        )
        .expect("login data");
        assert_eq!(data.serial, "s");
        let shown = format!("{data:?}");
        for secret in ["\"c\"", "\"v\"", "\"s\"", "\"u\"", "c,", "v,"] {
            assert!(!shown.contains(secret), "{shown}");
        }
        assert_eq!(
            parse_login_data(r#"{"url":"u"}"#),
            Err(JsonFailure::WrongShape)
        );
        assert_eq!(parse_login_data("Traceback"), Err(JsonFailure::NotJson));
        assert!(!JsonFailure::NotJson.message().contains("Traceback"));
    }

    #[test]
    fn list_updates_reads_ids_and_treats_no_output_as_none() {
        assert_eq!(parse_list_updates(""), Ok(vec![]));
        assert_eq!(parse_list_updates("[]\n"), Ok(vec![]));
        assert_eq!(
            parse_list_updates("[\"a\", \"b\"]\n"),
            Ok(vec!["a".to_string(), "b".to_string()])
        );
        assert_eq!(parse_list_updates("\n"), Err(JsonFailure::NotJson));
        assert_eq!(parse_list_updates("{}"), Err(JsonFailure::WrongShape));
        assert_eq!(parse_list_updates("[1]"), Err(JsonFailure::WrongShape));
    }

    #[test]
    fn install_info_reads_the_size_as_the_op_does() {
        assert_eq!(
            parse_install_info("{\"download_size\": 23148356418}\n")
                .map(|size| size.map(|s| s.to_value())),
            Ok(Some(serde_json::json!(23148356418u64)))
        );
        assert_eq!(parse_install_info("{}"), Ok(None));
        assert_eq!(parse_install_info("[1]"), Ok(None));
        assert_eq!(parse_install_info("null"), Err(JsonFailure::WrongShape));
        assert_eq!(parse_install_info("x"), Err(JsonFailure::NotJson));
        assert_eq!(parse_install_info(""), Err(JsonFailure::NotJson));
    }
}
