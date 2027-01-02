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

/// The crate's `tests/fixtures` directory.
pub fn fixtures_root() -> std::path::PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("fixtures")
}

fn read_json(path: &std::path::Path) -> Value {
    let text = std::fs::read_to_string(path)
        .unwrap_or_else(|e| panic!("cannot read {}: {e}", path.display()));
    serde_json::from_str(&text).unwrap_or_else(|e| panic!("{} is not JSON: {e}", path.display()))
}

/// A golden slice's directory: `fixtures/golden/<slice>`.
pub fn golden_dir(slice: &str) -> std::path::PathBuf {
    fixtures_root().join("golden").join(slice)
}

/// A slice's `MANIFEST.json`: `(count, floor)`.
pub fn manifest_of(dir: &std::path::Path) -> (usize, usize) {
    let manifest = read_json(&dir.join("MANIFEST.json"));
    let number = |key: &str| {
        manifest[key]
            .as_u64()
            .unwrap_or_else(|| panic!("{}: MANIFEST.{key} is not a number", dir.display()))
            as usize
    };
    (number("count"), number("floor"))
}

/// Every case file of a golden slice, sorted by name (`MANIFEST.json` and a slice's `deltas.json` are not cases).
pub fn golden_cases(slice: &str) -> Vec<(String, Value)> {
    let dir = golden_dir(slice);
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

/// Which pipe a chunk arrived on.
pub use gamelib_core::process::Pipe;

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
    /// The text of one pipe, in arrival order (the unit `parserMatchCounts` counts over).
    pub fn pipe_text(&self, pipe: Pipe) -> String {
        self.chunks
            .iter()
            .filter(|c| c.pipe == pipe)
            .map(|c| c.text.as_str())
            .collect()
    }

    /// The recorded exit: a non-zero code or a signal is an errored run.
    pub fn errored(&self) -> bool {
        let exit = &self.meta["exit"];
        exit["code"].as_i64().is_some_and(|code| code != 0) || exit["signal"].is_string()
    }
}

/// The abort id Rust gives a recorded runner call: the recorded one, except that the details read has its own (delta
/// `nile-install-info-has-its-own-abort-id`).
pub fn expected_abort_id(recorded: &Value) -> Value {
    let id = recorded.get("abortId").cloned().unwrap_or(Value::Null);
    let is_info = recorded["commandParts"]
        .as_array()
        .is_some_and(|words| words.iter().any(|word| word == "--info"));
    match id.as_str() {
        Some(app) if is_info => Value::from(format!("{app}/install-info")),
        _ => id,
    }
}

/// A committed transcript by case id. Panics, naming the path, when a file is missing or malformed: a test seam, not a
/// runtime path.
pub fn load_transcript_named(case_id: &str) -> Transcript {
    let dir = fixtures_root().join("transcripts").join(case_id);
    assert!(
        dir.is_dir(),
        "no transcript case {case_id} at {}",
        dir.display()
    );
    let chunks = read_json(&dir.join("chunks.json"));
    let chunks = chunks
        .as_array()
        .unwrap_or_else(|| panic!("{case_id}: chunks.json is not an array"))
        .iter()
        .map(|chunk| Chunk {
            pipe: match chunk["pipe"].as_str() {
                Some("stdout") => Pipe::Stdout,
                Some("stderr") => Pipe::Stderr,
                other => panic!("{case_id}: a chunk's pipe is {other:?}"),
            },
            text: chunk["text"].as_str().unwrap_or("").to_string(),
        })
        .collect();
    Transcript {
        case_id: case_id.to_string(),
        chunks,
        meta: read_json(&dir.join("meta.json")),
    }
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

/// How a transcript's pieces are cut when replayed (`fragment` of the oracle harness, `nileOracle/harness.ts`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Fragmentation {
    /// The chunks as captured.
    Recorded,
    /// Whole lines, one piece per line.
    Line,
    /// One piece per pipe, in the order the pipes first appeared.
    Whole,
    /// `Line`, with each line of two or more characters cut in half before its terminator.
    SplitMidLine,
}

impl Fragmentation {
    /// The mode name a golden records (`input.mode`, `reply[].fragment`).
    pub fn from_name(name: &str) -> Option<Fragmentation> {
        match name {
            "recorded" => Some(Fragmentation::Recorded),
            "line" => Some(Fragmentation::Line),
            "whole" => Some(Fragmentation::Whole),
            "split-mid-line" => Some(Fragmentation::SplitMidLine),
            _ => None,
        }
    }
}

/// `text.replace(/\r?\n/g, '\r\n')`.
fn to_crlf(text: &str) -> String {
    text.replace("\r\n", "\n").replace('\n', "\r\n")
}

/// Re-cuts a transcript's chunks the way a pipe could have delivered them, in the way the oracle harness does. The
/// text of each pipe, joined, is the same in every mode (and in CRLF form with each `\n` as `\r\n`). Lengths are
/// counted in characters, which equals the TypeScript's UTF-16 units for the BMP text the transcripts hold.
pub fn fragment(chunks: &[Chunk], mode: Fragmentation, crlf: bool) -> Vec<Chunk> {
    let source: Vec<Chunk> = chunks
        .iter()
        .map(|c| Chunk {
            pipe: c.pipe,
            text: if crlf {
                to_crlf(&c.text)
            } else {
                c.text.clone()
            },
        })
        .collect();
    match mode {
        Fragmentation::Recorded => source.into_iter().filter(|c| !c.text.is_empty()).collect(),
        Fragmentation::Whole => {
            let mut order: Vec<Pipe> = Vec::new();
            for c in &source {
                if !order.contains(&c.pipe) {
                    order.push(c.pipe);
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
            let mut lines: Vec<Chunk> = Vec::new();
            let mut held = [String::new(), String::new()];
            let slot = |pipe: Pipe| usize::from(pipe == Pipe::Stderr);
            for c in &source {
                let held = &mut held[slot(c.pipe)];
                held.push_str(&c.text);
                while let Some(at) = held.find('\n') {
                    let rest = held.split_off(at + 1);
                    lines.push(Chunk {
                        pipe: c.pipe,
                        text: std::mem::replace(held, rest),
                    });
                }
            }
            for pipe in [Pipe::Stdout, Pipe::Stderr] {
                if !held[slot(pipe)].is_empty() {
                    lines.push(Chunk {
                        pipe,
                        text: std::mem::take(&mut held[slot(pipe)]),
                    });
                }
            }
            if mode == Fragmentation::Line {
                return lines;
            }
            let mut out = Vec::new();
            for line in lines {
                let content = line
                    .text
                    .strip_suffix('\n')
                    .map(|t| t.strip_suffix('\r').unwrap_or(t))
                    .unwrap_or(&line.text);
                let length = content.chars().count();
                if length < 2 {
                    out.push(line);
                    continue;
                }
                let cut = line
                    .text
                    .char_indices()
                    .nth(length / 2)
                    .map_or(line.text.len(), |(at, _)| at);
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

/// The pieces a recorded `delivered` list holds (`[{ pipe, text }]`).
pub fn delivered_pieces(value: &Value) -> Vec<Chunk> {
    value
        .as_array()
        .unwrap_or_else(|| panic!("a delivered list is not an array"))
        .iter()
        .map(|piece| Chunk {
            pipe: match piece["pipe"].as_str() {
                Some("stdout") => Pipe::Stdout,
                Some("stderr") => Pipe::Stderr,
                other => panic!("a delivered piece's pipe is {other:?}"),
            },
            text: piece["text"].as_str().unwrap_or("").to_string(),
        })
        .collect()
}

/// The pieces a `golden/parsers` case delivers: the case's transcript cut by its mode and CRLF flag. Every non-empty
/// entry of the recording's `delivered` must equal them, so the cut here is the cut there.
pub fn parsers_case_pieces(name: &str, case: &Value) -> Result<Vec<Chunk>, String> {
    let input = &case["input"];
    let transcript = input["transcript"]
        .as_str()
        .ok_or_else(|| format!("{name}: no transcript"))?;
    let mode = input["mode"]
        .as_str()
        .and_then(Fragmentation::from_name)
        .ok_or_else(|| format!("{name}: unknown mode {:?}", input["mode"]))?;
    let crlf = input["crlf"].as_bool().unwrap_or(false);
    let pieces = fragment(&load_transcript_named(transcript).chunks, mode, crlf);
    let delivered = case["delivered"]
        .as_array()
        .ok_or_else(|| format!("{name}: no delivered"))?;
    for (at, entry) in delivered.iter().enumerate() {
        if entry.as_array().is_some_and(|list| !list.is_empty())
            && delivered_pieces(entry) != pieces
        {
            return Err(format!(
                "{name}: delivered[{at}] is not the cut {mode:?} of {transcript}"
            ));
        }
    }
    Ok(pieces)
}
