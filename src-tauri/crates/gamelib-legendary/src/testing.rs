//! Test seams behind the `testing` feature: the committed transcript and golden loaders and the
//! fragmentation the TypeScript oracle harness (`legendaryOracle/harness.ts`) uses, so a Rust replay cuts a
//! transcript exactly as the recording did. Never part of a shipped build.

use std::path::{Path, PathBuf};

use serde_json::Value;

/// The committed fixtures: `tests/fixtures` of this crate.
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

/// Every case file of a golden slice, sorted by name (the `MANIFEST.json` is not a case).
pub fn golden_cases(slice: &str) -> Vec<(String, Value)> {
    let dir = golden_dir(slice);
    let mut names: Vec<String> = std::fs::read_dir(&dir)
        .unwrap_or_else(|e| panic!("cannot list {}: {e}", dir.display()))
        .filter_map(Result::ok)
        .map(|entry| entry.file_name().to_string_lossy().into_owned())
        .filter(|name| name.ends_with(".json") && name != "MANIFEST.json")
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

#[cfg(test)]
mod tests {
    use super::*;

    fn chunk(pipe: Pipe, text: &str) -> Chunk {
        Chunk {
            pipe,
            text: text.to_string(),
        }
    }

    #[test]
    fn line_rejoins_a_line_a_chunk_cut_and_keeps_the_tail() {
        let chunks = [
            chunk(Pipe::Stderr, "ab"),
            chunk(Pipe::Stdout, "x\n"),
            chunk(Pipe::Stderr, "c\nde"),
        ];
        let lines = fragment(&chunks, Fragmentation::Line, false);
        assert_eq!(
            lines,
            vec![
                chunk(Pipe::Stdout, "x\n"),
                chunk(Pipe::Stderr, "abc\n"),
                chunk(Pipe::Stderr, "de"),
            ]
        );
    }

    #[test]
    fn whole_is_one_piece_per_pipe_in_first_appearance_order() {
        let chunks = [
            chunk(Pipe::Stderr, "a\n"),
            chunk(Pipe::Stdout, "b\n"),
            chunk(Pipe::Stderr, "c\n"),
        ];
        let whole = fragment(&chunks, Fragmentation::Whole, false);
        assert_eq!(
            whole,
            vec![chunk(Pipe::Stderr, "a\nc\n"), chunk(Pipe::Stdout, "b\n")]
        );
    }

    #[test]
    fn split_mid_line_cuts_before_the_terminator_and_crlf_keeps_it_whole() {
        let chunks = [chunk(Pipe::Stderr, "abcd\nx\n")];
        let split = fragment(&chunks, Fragmentation::SplitMidLine, false);
        assert_eq!(
            split,
            vec![
                chunk(Pipe::Stderr, "ab"),
                chunk(Pipe::Stderr, "cd\n"),
                chunk(Pipe::Stderr, "x\n"),
            ]
        );
        let crlf = fragment(&chunks, Fragmentation::Whole, true);
        assert_eq!(crlf, vec![chunk(Pipe::Stderr, "abcd\r\nx\r\n")]);
    }
}
