//! Test seams behind the `testing` feature: the committed transcript and golden loaders, the fragmentation the
//! TypeScript oracle harness (`gogOracle/harness.ts`) uses, so a Rust replay cuts a transcript exactly as the
//! recording did, and the corpus floor assertion (D-13). Never part of a shipped build.
//!
//! Fixtures live under `tests/fixtures` of this crate: `transcripts/<case>/{chunks,meta}.json` (the meta's
//! `gogdlVersion` names the gogdl build the case was recorded from, D-05) and `golden/<slice>/<case>.json` with a
//! `MANIFEST.json` of `{count, floor}`.

use std::path::{Path, PathBuf};

use serde_json::Value;

pub fn fixtures_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("fixtures")
}

/// Which pipe a chunk arrived on.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Pipe {
    Stdout,
    Stderr,
}

/// One piece of output as a parser is handed it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Chunk {
    pub pipe: Pipe,
    pub text: String,
}

/// A committed transcript case: the chunks as captured and its `meta.json`.
#[derive(Debug, Clone)]
pub struct Transcript {
    pub case_id: String,
    pub chunks: Vec<Chunk>,
    pub meta: Value,
}

impl Transcript {
    /// Every chunk's text joined in arrival order (both pipes, as the TS `loadTranscript` does).
    pub fn text(&self) -> String {
        self.chunks.iter().map(|c| c.text.as_str()).collect()
    }

    /// The text of one pipe, in arrival order (the unit `parserMatchCounts` counts over).
    pub fn pipe_text(&self, pipe: Pipe) -> String {
        self.chunks
            .iter()
            .filter(|c| c.pipe == pipe)
            .map(|c| c.text.as_str())
            .collect()
    }

    /// The gogdl build the case was recorded from (`meta.gogdlVersion`, D-05), when the meta names one.
    pub fn gogdl_version(&self) -> Option<&str> {
        self.meta["gogdlVersion"].as_str()
    }

    /// The recorded exit: a non-zero code or a signal is an errored run.
    pub fn errored(&self) -> bool {
        let exit = &self.meta["exit"];
        exit["code"].as_i64().is_some_and(|code| code != 0) || exit["signal"].is_string()
    }
}

fn read_json(path: &Path) -> Value {
    let text = std::fs::read_to_string(path)
        .unwrap_or_else(|e| panic!("cannot read {}: {e}", path.display()));
    serde_json::from_str(&text).unwrap_or_else(|e| panic!("{} is not JSON: {e}", path.display()))
}

/// Reads a transcript case directory (`chunks.json` and `meta.json`). Panics, naming the path, when a file is
/// missing or malformed: a test seam, not a runtime path.
pub fn load_transcript(case_dir: &Path) -> Transcript {
    let chunks = read_json(&case_dir.join("chunks.json"));
    let chunks = chunks
        .as_array()
        .unwrap_or_else(|| panic!("{}: chunks.json is not an array", case_dir.display()))
        .iter()
        .map(|chunk| Chunk {
            pipe: match chunk["pipe"].as_str() {
                Some("stdout") => Pipe::Stdout,
                Some("stderr") => Pipe::Stderr,
                other => panic!("{}: a chunk's pipe is {other:?}", case_dir.display()),
            },
            text: chunk["text"].as_str().unwrap_or("").to_string(),
        })
        .collect();
    Transcript {
        case_id: case_dir
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default(),
        chunks,
        meta: read_json(&case_dir.join("meta.json")),
    }
}

/// A committed transcript by case id.
pub fn load_transcript_named(case_id: &str) -> Transcript {
    let dir = fixtures_root().join("transcripts").join(case_id);
    assert!(
        dir.is_dir(),
        "no transcript case {case_id} at {}",
        dir.display()
    );
    load_transcript(&dir)
}

/// Every committed transcript case id, sorted.
pub fn list_transcript_ids() -> Vec<String> {
    let mut ids: Vec<String> = std::fs::read_dir(fixtures_root().join("transcripts"))
        .unwrap_or_else(|e| panic!("cannot list the transcripts: {e}"))
        .filter_map(Result::ok)
        .filter(|entry| entry.path().is_dir())
        .map(|entry| entry.file_name().to_string_lossy().into_owned())
        .collect();
    ids.sort();
    ids
}

/// A slice's `MANIFEST.json`: `(count, floor)` for `fixtures/<dir>/<slice>/MANIFEST.json`.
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

/// A golden slice's directory: `fixtures/golden/<slice>`.
pub fn golden_dir(slice: &str) -> PathBuf {
    fixtures_root().join("golden").join(slice)
}

/// Every case file of a golden slice, sorted by name (the `MANIFEST.json` and a slice's `deltas.json` are not cases).
pub fn golden_cases(slice: &str) -> Vec<(String, Value)> {
    golden_cases_in(&golden_dir(slice))
}

/// [`golden_cases`] over any directory (a test builds its own).
pub fn golden_cases_in(dir: &Path) -> Vec<(String, Value)> {
    let mut names: Vec<String> = std::fs::read_dir(dir)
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

/// A JSON object read with its entries in file order. `serde_json::Value` objects sort their keys here (the
/// `preserve_order` feature is off), and the argv builder's parameters follow the TS object's insertion order.
#[derive(Debug, Clone, PartialEq)]
pub struct OrderedObject(pub Vec<(String, Value)>);

impl<'de> serde::Deserialize<'de> for OrderedObject {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct Entries;
        impl<'de> serde::de::Visitor<'de> for Entries {
            type Value = OrderedObject;

            fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                f.write_str("a JSON object")
            }

            fn visit_map<A: serde::de::MapAccess<'de>>(
                self,
                mut map: A,
            ) -> Result<OrderedObject, A::Error> {
                let mut entries = Vec::new();
                while let Some(entry) = map.next_entry::<String, Value>()? {
                    entries.push(entry);
                }
                Ok(OrderedObject(entries))
            }
        }
        deserializer.deserialize_map(Entries)
    }
}

/// The `input` object of a golden case file with its keys in file order.
pub fn golden_case_input_in_order(slice: &str, case: &str) -> Vec<(String, Value)> {
    #[derive(serde::Deserialize)]
    struct WithInput {
        input: OrderedObject,
    }
    let path = golden_dir(slice).join(format!("{case}.json"));
    let text = std::fs::read_to_string(&path)
        .unwrap_or_else(|e| panic!("cannot read {}: {e}", path.display()));
    let parsed: WithInput = serde_json::from_str(&text)
        .unwrap_or_else(|e| panic!("{} has no input object: {e}", path.display()));
    parsed.input.0
}

/// How a transcript is cut into the pieces a parser is handed (the TS `FragmentMode`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Fragmentation {
    /// The chunks as captured.
    Recorded,
    /// Whole lines, one piece per line; the last partial line of a pipe at the end.
    Line,
    /// One piece per pipe, in the order the pipes first appeared.
    Whole,
    /// `Line`, with each line of two or more characters cut in half before its terminator.
    SplitMidLine,
}

impl Fragmentation {
    /// All four, in the order the oracle records them.
    pub const ALL: [Fragmentation; 4] = [
        Fragmentation::Recorded,
        Fragmentation::Line,
        Fragmentation::Whole,
        Fragmentation::SplitMidLine,
    ];
}

/// `text.replace(/\r?\n/g, '\r\n')`.
fn to_crlf(text: &str) -> String {
    text.replace("\r\n", "\n").replace('\n', "\r\n")
}

/// Re-cuts `chunks` the way a pipe could have delivered them (`harness.ts` `fragment`). The text of each pipe,
/// joined, is the same in every mode; with `crlf` every `\n` is `\r\n`.
pub fn fragment(chunks: &[Chunk], mode: Fragmentation, crlf: bool) -> Vec<Chunk> {
    let source: Vec<Chunk> = chunks
        .iter()
        .map(|chunk| Chunk {
            pipe: chunk.pipe,
            text: if crlf {
                to_crlf(&chunk.text)
            } else {
                chunk.text.clone()
            },
        })
        .collect();
    match mode {
        Fragmentation::Recorded => source.into_iter().filter(|c| !c.text.is_empty()).collect(),
        Fragmentation::Whole => {
            let mut order: Vec<Pipe> = Vec::new();
            for chunk in &source {
                if !order.contains(&chunk.pipe) {
                    order.push(chunk.pipe);
                }
            }
            order
                .into_iter()
                .filter_map(|pipe| {
                    let text: String = source
                        .iter()
                        .filter(|c| c.pipe == pipe)
                        .map(|c| c.text.as_str())
                        .collect();
                    (!text.is_empty()).then_some(Chunk { pipe, text })
                })
                .collect()
        }
        Fragmentation::Line | Fragmentation::SplitMidLine => {
            let lines = split_lines(&source);
            if mode == Fragmentation::Line {
                return lines;
            }
            let mut out = Vec::new();
            for line in lines {
                let content = line
                    .text
                    .strip_suffix("\r\n")
                    .or_else(|| line.text.strip_suffix('\n'))
                    .unwrap_or(&line.text);
                let units = content.encode_utf16().count();
                if units < 2 {
                    out.push(line);
                    continue;
                }
                let cut = char_boundary_at_unit(&line.text, units / 2);
                out.push(Chunk {
                    pipe: line.pipe,
                    text: line.text[..cut].to_string(),
                });
                out.push(Chunk {
                    pipe: line.pipe,
                    text: line.text[cut..].to_string(),
                });
            }
            out
        }
    }
}

/// Lines per pipe (a line a recorded chunk cut is rejoined), the unterminated tail of a pipe at the end,
/// stdout before stderr.
fn split_lines(source: &[Chunk]) -> Vec<Chunk> {
    let mut lines = Vec::new();
    let mut held = [String::new(), String::new()];
    let slot = |pipe: Pipe| usize::from(pipe == Pipe::Stderr);
    for chunk in source {
        let held = &mut held[slot(chunk.pipe)];
        held.push_str(&chunk.text);
        while let Some(newline) = held.find('\n') {
            let rest = held.split_off(newline + 1);
            lines.push(Chunk {
                pipe: chunk.pipe,
                text: std::mem::replace(held, rest),
            });
        }
    }
    for pipe in [Pipe::Stdout, Pipe::Stderr] {
        let tail = std::mem::take(&mut held[slot(pipe)]);
        if !tail.is_empty() {
            lines.push(Chunk { pipe, text: tail });
        }
    }
    lines
}

/// The byte offset of the first character boundary at or after UTF-16 unit `unit` of `text` (the TS cut is in
/// code units; a transcript with a character outside the BMP cannot be cut inside its pair here).
fn char_boundary_at_unit(text: &str, unit: usize) -> usize {
    let mut seen = 0;
    for (offset, c) in text.char_indices() {
        if seen >= unit {
            return offset;
        }
        seen += c.len_utf16();
    }
    text.len()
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

/// A recorded `Running elevated <program> <args>` line as Rust writes it (`gog-elevated-log-names-no-path`): the program (up to its
/// `.exe`) is `<path>` and the value of a `/DIR=` or `/supportDir=` switch is `<path>`, every switch name and every other
/// argument kept. Written over the line's text, not over Rust's own rule, so a replay that compares Rust's line with this one
/// holds the rule. Any other line is returned as it is.
pub fn elevated_line_without_path(text: &str) -> String {
    let Some(rest) = text.strip_prefix("Running elevated ") else {
        return text.to_string();
    };
    let end = rest.match_indices(".exe").find_map(|(at, found)| {
        let after = &rest[at + found.len()..];
        (after.is_empty() || after.starts_with(' ')).then_some(at + found.len())
    });
    let Some(end) = end else {
        return text.to_string();
    };
    let mut pieces = rest[end..].split(" /");
    let mut out = format!(
        "Running elevated <path>{}",
        pieces.next().unwrap_or_default()
    );
    for piece in pieces {
        out.push_str(" /");
        match piece.split_once('=') {
            Some((name, _)) if ["dir", "supportdir"].contains(&name.to_lowercase().as_str()) => {
                out.push_str(name);
                out.push_str("=<path>");
            }
            _ => out.push_str(piece),
        }
    }
    out
}

/// The path tokens the ten golden families write where a real root stood in the recording (measured over
/// `tests/fixtures/golden`). A replay swaps the real root for its token, and the text after a token is a path.
pub const PATH_PLACEHOLDERS: &[&str] = &[
    "<HOME>",
    "<CONFIG>",
    "<BIN>",
    "<ARCH>",
    "<TOOLS>",
    "<SCRATCH>",
    "<INSTALL>",
];

/// Whether this test binary runs on a Windows host. Handed to [`host_form`] as a plain `bool` so the function is
/// compiled, and its both arms testable, on every OS (a `#[cfg(windows)]` block would be invisible to the darwin
/// clippy ratchet).
pub const HOST_WINDOWS: bool = cfg!(windows);

/// `text` with every path that follows one of `placeholders` spelled with `/` only. A golden writes
/// `<TOOLS>/redist/legendary/x.exe`; on Windows the engine joins with `\`, so the replay's `real -> placeholder`
/// swap leaves `<TOOLS>\redist\legendary/x.exe`. A mixed-separator path names the same file on Windows, so the
/// separators after a placeholder are made one before the comparison. A path ends at a quote or whitespace; text
/// outside such a path keeps its backslashes (`HKEY_CLASSES_ROOT\com.epicgames.launcher`). This is the 91 D-47
/// helper of `gamelib-legendary`, unchanged.
pub fn slash_after_placeholders(text: &str, placeholders: &[&str]) -> String {
    slash_tails(text, placeholders, |c| {
        c == '"' || c == '\'' || c.is_whitespace()
    })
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
