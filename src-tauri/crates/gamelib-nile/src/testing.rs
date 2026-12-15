//! Test seams behind the `testing` feature: the host-form helpers a Windows replay compares through and the corpus
//! floor assertion (D-13). Never part of a shipped build.

use serde_json::Value;

/// Whether this build runs on Windows.
pub const HOST_WINDOWS: bool = cfg!(windows);

/// The corpus floor (D-13): prints `<family> compared N floor N` and fails when fewer cases were compared than the
/// floor says a family must compare, so a loader that silently finds nothing cannot pass.
pub fn assert_floor(family: &str, compared: usize, floor: usize) {
    println!("{family} compared {compared} floor {floor}");
    assert!(
        compared >= floor,
        "{family}: compared {compared} cases, below the floor of {floor}"
    );
}

/// The text of a comparison in the form a Windows host produces for it, so a darwin or linux recording replayed on
/// Windows can be compared with what the crate built there.
///
/// When `host_windows` is false this is the identity: macOS and Linux stay byte-exact. When it is true, after each
/// path placeholder every `\\` and `\` reads as `/`, up to the next `"`, `'`, newline or the end of the text.
/// Whitespace does not end the path (windows-latest run 49049417490 printed
/// `<HOME>/Library/Application Support/GameLib\gog_store\auth.json`, and `Application Support` has a space); the
/// next placeholder starts a new path. Text with no placeholder before it (`%APPDATA%\..\LocalLow`,
/// `reg add HKEY_CLASSES_ROOT\com`) keeps its backslashes.
pub fn host_form(text: &str, placeholders: &[&str], host_windows: bool) -> String {
    if !host_windows {
        return text.to_string();
    }
    slash_tails(text, placeholders, |c| c == '"' || c == '\'' || c == '\n')
}

/// [`host_form`] over every string in `value` (arrays and objects walked; keys are left untouched).
pub fn host_form_value(value: &Value, placeholders: &[&str], host_windows: bool) -> Value {
    match value {
        Value::String(text) => Value::String(host_form(text, placeholders, host_windows)),
        Value::Array(items) => Value::Array(
            items
                .iter()
                .map(|item| host_form_value(item, placeholders, host_windows))
                .collect(),
        ),
        Value::Object(map) => Value::Object(
            map.iter()
                .map(|(key, item)| {
                    (
                        key.clone(),
                        host_form_value(item, placeholders, host_windows),
                    )
                })
                .collect(),
        ),
        other => other.clone(),
    }
}

/// Every path tail after a placeholder with its backslashes (doubled, as JSON text spells them, or single) made `/`.
/// A tail ends where `ends` is true of a character.
fn slash_tails(text: &str, placeholders: &[&str], ends: impl Fn(char) -> bool) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some((at, placeholder)) = placeholders
        .iter()
        .filter_map(|p| rest.find(p).map(|at| (at, *p)))
        .min_by_key(|(at, _)| *at)
    {
        let tail_from = at + placeholder.len();
        out.push_str(&rest[..tail_from]);
        let tail = &rest[tail_from..];
        let end = tail.find(|c: char| ends(c)).unwrap_or(tail.len());
        out.push_str(&tail[..end].replace("\\\\", "/").replace('\\', "/"));
        rest = &tail[end..];
    }
    out.push_str(rest);
    out
}

/// `path` without a Windows verbatim prefix: `\\?\X:\...` becomes `X:\...` and `\\?\UNC\srv\share` becomes
/// `\\srv\share`; any other path is returned unchanged. Windows canonicalisation hands back the verbatim form (the
/// temp root printed as `\\?\C:\Users\runneradmin\AppData\Local\Temp\.tmpJUtFsF`), and Windows rejects `/` under
/// that prefix (os error 123), so a test that joins onto such a root, or compares it with a recording, drops the prefix
/// first. Pure string work, compiled on every OS.
pub fn plain_root(path: &str) -> String {
    match path.strip_prefix("\\\\?\\") {
        Some(rest) => match rest.strip_prefix("UNC\\") {
            Some(share) => format!("\\\\{share}"),
            None => rest.to_string(),
        },
        None => path.to_string(),
    }
}
