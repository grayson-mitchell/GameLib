//! Test seams behind the `testing` feature: the committed golden loaders, the host-form helpers a Windows replay compares
//! through and the corpus floor assertion (D-13). Never part of a shipped build.
//!
//! Fixtures live under `tests/fixtures/golden/<family>/<case>.json` of this crate, each family with a `MANIFEST.json` of
//! `{count, floor}` and, when a replay departs from the recording on purpose, a `deltas.json`.

use std::path::{Path, PathBuf};

use serde_json::Value;

/// Whether this build runs on Windows.
pub const HOST_WINDOWS: bool = cfg!(windows);

pub fn fixtures_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("fixtures")
}

/// A golden family's directory: `fixtures/golden/<family>`.
pub fn golden_dir(family: &str) -> PathBuf {
    fixtures_root().join("golden").join(family)
}

/// Reads one JSON file; a missing or malformed one is a test defect, so this panics naming the file.
pub fn read_json(path: &Path) -> Value {
    let text = std::fs::read_to_string(path)
        .unwrap_or_else(|e| panic!("cannot read {}: {e}", path.display()));
    serde_json::from_str(&text).unwrap_or_else(|e| panic!("{} is not JSON: {e}", path.display()))
}

/// A family's `MANIFEST.json`: `(count, floor)`.
pub fn manifest_of(dir: &Path) -> (usize, usize) {
    let manifest = read_json(&dir.join("MANIFEST.json"));
    let number = |key: &str| {
        manifest[key]
            .as_u64()
            .unwrap_or_else(|| panic!("{}: MANIFEST.{key} is not a number", dir.display()))
            as usize
    };
    (number("count"), number("floor"))
}

/// Every case file of a golden family, sorted by name (the `MANIFEST.json` and a family's `deltas.json` are not cases).
pub fn golden_cases(family: &str) -> Vec<(String, Value)> {
    let dir = golden_dir(family);
    let mut names: Vec<String> = std::fs::read_dir(&dir)
        .unwrap_or_else(|e| panic!("cannot list {}: {e}", dir.display()))
        .filter_map(Result::ok)
        .map(|entry| entry.file_name().to_string_lossy().into_owned())
        .filter(|name| name.ends_with(".json") && name != "MANIFEST.json" && name != "deltas.json")
        .collect();
    names.sort();
    names
        .into_iter()
        .map(|name| {
            let case = read_json(&dir.join(&name));
            (name.trim_end_matches(".json").to_string(), case)
        })
        .collect()
}

/// The corpus floor (D-13): prints `<family> compared N floor N` and fails when fewer cases were compared than the
/// floor says a family must compare, so a loader that silently finds nothing cannot pass.
pub fn assert_floor(family: &str, compared: usize, floor: usize) {
    println!("{family} compared {compared} floor {floor}");
    assert!(
        compared >= floor,
        "{family}: compared {compared} cases, below the floor of {floor}"
    );
}

/// The path tokens the golden families write where a real root stood in the recording.
pub const PATH_PLACEHOLDERS: &[&str] = &["<HOME>", "<CONFIG>", "<BIN>", "<TOOLS>"];

/// The text of a comparison in the form a Windows host produces for it, so a darwin or linux recording replayed on Windows can
/// be compared with what the crate built there. The identity off Windows: macOS and Linux stay byte-exact. On Windows, after
/// each path placeholder every `\\` and `\` reads as `/`, up to the next `"`, `'`, newline or the end of the text.
pub fn host_form(text: &str, placeholders: &[&str], host_windows: bool) -> String {
    if !host_windows {
        return text.to_string();
    }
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
        let end = tail.find(['"', '\'', '\n']).unwrap_or(tail.len());
        out.push_str(&tail[..end].replace("\\\\", "/").replace('\\', "/"));
        rest = &tail[end..];
    }
    out.push_str(rest);
    out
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

/// `path` without a Windows verbatim prefix: `\\?\X:\...` becomes `X:\...` and `\\?\UNC\srv\share` becomes `\\srv\share`;
/// any other path is returned unchanged. Pure string work, compiled on every OS.
pub fn plain_root(path: &str) -> String {
    match path.strip_prefix("\\\\?\\") {
        Some(rest) => match rest.strip_prefix("UNC\\") {
            Some(share) => format!("\\\\{share}"),
            None => rest.to_string(),
        },
        None => path.to_string(),
    }
}
