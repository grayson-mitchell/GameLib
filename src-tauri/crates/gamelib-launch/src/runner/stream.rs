//! What the runner writes to and reads from while a child runs: the log hand-off (the caller's log
//! writers, as typed targets), the log sink they go through, the output sink a caller that watches the
//! stream is given, and the byte window the result is built from: the last 4 MiB of each stream
//! (88.2-07, D-02, D-30 interim; counted in bytes since quick 261128-spr).
//!
//! Every log entry here is a `gamelib_log` entry for a typed target, never a path; the sink is the one
//! seam, so the app writes through `gamelib-log` and a test records.

use std::collections::VecDeque;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;

use gamelib_core::clock::Clock;
use gamelib_core::paths::LogTarget;
use gamelib_core::process::Pipe;
use gamelib_engine::sinks::EngineUi;
use gamelib_log::format::is_js_space;
use gamelib_log::frame::{target_of, FrameTarget};
use gamelib_log::{Level, Prefix, SystemTz, TargetBatch, TzOffset};
use serde::{Deserialize, Serialize};
use serde_json::json;

/// Where log entries go. The app's is [`GamelibLogSink`]; a test's records what it was given.
pub trait LaunchLogSink: Send + Sync {
    /// The timestamp and local offset in minutes a structured line is stamped with, taken now.
    fn stamp(&self) -> (u64, i32);
    /// Hands batches to the log writer, in order.
    fn submit(&self, batches: Vec<TargetBatch>);
    /// A line for the general log (`gamelib.log`). The message is one line: a CR or LF in it is escaped.
    fn general(&self, prefix: Prefix, level: Level, msg: &str);
}

/// The sink over the process-wide `gamelib-log` writer. Does nothing before the writer is started.
pub struct GamelibLogSink {
    clock: Arc<dyn Clock>,
}

impl GamelibLogSink {
    pub fn new(clock: Arc<dyn Clock>) -> GamelibLogSink {
        GamelibLogSink { clock }
    }
}

impl LaunchLogSink for GamelibLogSink {
    fn stamp(&self) -> (u64, i32) {
        let now = self.clock.now_ms();
        (now, SystemTz.offset_minutes(now))
    }

    fn submit(&self, batches: Vec<TargetBatch>) {
        gamelib_log::submit(batches);
    }

    fn general(&self, prefix: Prefix, level: Level, msg: &str) {
        gamelib_log::log(prefix, level, msg);
    }
}

/// One log writer of the caller, as the sidecar hands it over: the typed target (the `LogFrameTarget`
/// shape, a validated name and never a path), whether its logs are disabled, and whether its rotation
/// is still owed.
#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct LogHandOff {
    pub target: FrameTarget,
    /// A disabled writer is never written to (and never rotates).
    #[serde(default)]
    pub disabled: bool,
    /// The writer's first accepted entry must carry the rotate flag. Rust sets it on the first entry it
    /// writes to this target and on no other.
    #[serde(default)]
    pub rotate: bool,
}

/// One target this call writes to, with the rotation it still owes.
#[derive(Debug)]
pub struct LogOut {
    target: LogTarget,
    rotate_owed: bool,
}

/// The targets of one call, resolved: a disabled writer and a target the log writer would refuse are
/// dropped here, so nothing below needs to ask again.
#[derive(Debug, Default)]
pub struct LogTargets {
    outs: Vec<LogOut>,
}

impl LogTargets {
    pub fn resolve(hand_off: Vec<LogHandOff>) -> LogTargets {
        let outs = hand_off
            .into_iter()
            .filter(|h| !h.disabled)
            .filter_map(|h| {
                target_of(h.target).ok().map(|target| LogOut {
                    target,
                    rotate_owed: h.rotate,
                })
            })
            .collect();
        LogTargets { outs }
    }

    pub fn is_empty(&self) -> bool {
        self.outs.is_empty()
    }

    /// Whether an enabled out of this call has `target`: what a call that must know whether it writes to one
    /// log (a game's own launch log) asks. A disabled hand-off was dropped by [`LogTargets::resolve`].
    pub fn writes_to(&self, target: &LogTarget) -> bool {
        self.outs.iter().any(|out| &out.target == target)
    }

    /// One batch per target, each holding the entries `entries_for` builds for it, with the rotation
    /// claimed on the target's first batch only.
    pub fn batches<F>(&mut self, mut entries_for: F) -> Vec<TargetBatch>
    where
        F: FnMut(usize) -> Vec<gamelib_log::Entry>,
    {
        let mut out = Vec::with_capacity(self.outs.len());
        for (index, target) in self.outs.iter_mut().enumerate() {
            let entries = entries_for(index);
            if entries.is_empty() {
                continue;
            }
            let rotate = std::mem::take(&mut target.rotate_owed);
            out.push(TargetBatch {
                target: target.target.clone(),
                rotate,
                entries,
            });
        }
        out
    }

    pub fn len(&self) -> usize {
        self.outs.len()
    }
}

/// Watches a run's output. Chunks arrive raw, in the order the pipes delivered them.
pub trait OutputSink: Send + Sync {
    fn chunk(&self, pipe: Pipe, text: &str);
    /// The child's pid, when the spawn seam reports one. The helper path has none (the spawn seam does
    /// not report a pid), so only the game path (88.2-10) calls this.
    fn spawned(&self, _pid: u32) {}
}

/// Drops everything: a caller that does not watch the stream.
pub struct NullSink;

impl OutputSink for NullSink {
    fn chunk(&self, _pipe: Pipe, _text: &str) {}
}

/// Sends each chunk to the sidecar as a `runnerOutput` frame, `[{ streamId, seq, pipe, chunk }]`, and a
/// spawn as `runnerSpawned`, `[{ streamId, pid }]`, so the TS caller's `onOutput` runs.
pub struct UiOutputSink {
    ui: Arc<dyn EngineUi>,
    stream_id: String,
    seq: AtomicU64,
}

impl UiOutputSink {
    pub fn new(ui: Arc<dyn EngineUi>, stream_id: String) -> UiOutputSink {
        UiOutputSink {
            ui,
            stream_id,
            seq: AtomicU64::new(0),
        }
    }
}

impl OutputSink for UiOutputSink {
    fn chunk(&self, pipe: Pipe, text: &str) {
        let seq = self.seq.fetch_add(1, Ordering::SeqCst);
        let pipe = match pipe {
            Pipe::Stdout => "stdout",
            Pipe::Stderr => "stderr",
        };
        self.ui.send_to_sidecar(
            "runnerOutput",
            vec![json!({ "streamId": self.stream_id, "seq": seq, "pipe": pipe, "chunk": text })],
        );
    }

    fn spawned(&self, pid: u32) {
        self.ui.send_to_sidecar(
            "runnerSpawned",
            vec![json!({ "streamId": self.stream_id, "pid": pid })],
        );
    }
}

/// How many bytes of each stream a result keeps: 4 MiB, just above 50 reads of 64 KiB (the old
/// window's worst case, about 3.2 MiB), so a reply the old window held whole is not cut.
pub const WINDOW_BYTES: usize = 4 * 1024 * 1024;

/// `memoryLog` counted in bytes (quick 261128-spr): the raw text of one stream as it arrives, of which
/// a result keeps the last [`WINDOW_BYTES`], cut forward to a UTF-8 character boundary. A result is a
/// pure function of the stream, so where the operating system cut the pipe into reads does not change
/// it.
///
/// Memory stays at the cap plus one read: a push appends the read and drops whole front reads while the
/// reads behind them still hold the cap. The cut to the cap itself happens when a result is read.
#[derive(Debug, Default)]
pub struct ByteWindow {
    reads: VecDeque<String>,
    bytes: usize,
}

impl ByteWindow {
    pub fn new() -> ByteWindow {
        ByteWindow::default()
    }

    /// Keeps `text` as it arrived (an empty read adds nothing).
    pub fn push(&mut self, text: &str) {
        if text.is_empty() {
            return;
        }
        self.reads.push_back(text.to_string());
        self.bytes += text.len();
        while let Some(front) = self.reads.front() {
            if self.bytes - front.len() < WINDOW_BYTES {
                break;
            }
            self.bytes -= front.len();
            self.reads.pop_front();
        }
    }

    /// The last [`WINDOW_BYTES`] of the stream, untrimmed, starting on a character boundary.
    pub fn text(&self) -> String {
        let all = self.reads.iter().map(String::as_str).collect::<String>();
        if all.len() <= WINDOW_BYTES {
            return all;
        }
        let mut cut = all.len() - WINDOW_BYTES;
        while !all.is_char_boundary(cut) {
            cut += 1;
        }
        all[cut..].to_string()
    }

    /// [`ByteWindow::text`] with the whitespace JavaScript's `trim` strips taken off both ends, once.
    pub fn trimmed(&self) -> String {
        self.text().trim_matches(is_js_space).to_string()
    }

    /// The bytes held in memory (at most [`WINDOW_BYTES`] plus the largest single read).
    #[cfg(test)]
    fn held_bytes(&self) -> usize {
        self.reads.iter().map(String::len).sum()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The characters a split has to keep whole: multi-byte letters, CJK, an emoji, CRLF, a tab, U+0085
    /// (not JS whitespace) and U+FEFF (JS whitespace) at both ends and inside.
    const SPLIT_STREAM: &str =
        "\u{FEFF}\t \r\ncafé 日本語 \u{1F600} x\u{0085}y\r\n\u{FEFF}{\"k\": \"naïve Ж\"}\n\t\u{FEFF}";

    fn window_of(reads: &[&str]) -> ByteWindow {
        let mut window = ByteWindow::new();
        for read in reads {
            window.push(read);
        }
        window
    }

    /// Every way of cutting `stream` the test is about, as lists of reads.
    fn splits(stream: &str) -> Vec<Vec<&str>> {
        let bounds: Vec<usize> = stream
            .char_indices()
            .map(|(i, _)| i)
            .chain(std::iter::once(stream.len()))
            .collect();
        let mut out = vec![vec![stream]];
        out.push(bounds.windows(2).map(|w| &stream[w[0]..w[1]]).collect());
        for n in [2usize, 3, 5] {
            let picks: Vec<usize> = bounds.iter().copied().step_by(n).collect();
            let mut cuts = picks;
            if *cuts.last().unwrap() != stream.len() {
                cuts.push(stream.len());
            }
            out.push(cuts.windows(2).map(|w| &stream[w[0]..w[1]]).collect());
        }
        for at in &bounds {
            out.push(vec![&stream[..*at], &stream[*at..]]);
        }
        out
    }

    #[test]
    fn one_stream_gives_one_answer_however_it_was_cut_into_reads() {
        let want_trimmed = SPLIT_STREAM.trim_matches(is_js_space);
        assert_ne!(
            want_trimmed, SPLIT_STREAM,
            "the stream must have edge whitespace"
        );
        for reads in splits(SPLIT_STREAM) {
            let window = window_of(&reads);
            assert_eq!(window.text(), SPLIT_STREAM, "reads: {reads:?}");
            assert_eq!(window.trimmed(), want_trimmed, "reads: {reads:?}");
        }
    }

    #[test]
    fn a_result_is_the_raw_tail_trimmed_once() {
        let window = window_of(&["  a\n", "\n \n", "\u{0085}b\u{FEFF}"]);
        // U+0085 is not JS whitespace, U+FEFF is; whitespace inside is kept.
        assert_eq!(window.text(), "  a\n\n \n\u{0085}b\u{FEFF}");
        assert_eq!(window.trimmed(), "a\n\n \n\u{0085}b");

        let window = window_of(&["{\"title\": \"Alpha", " Game\"}\n"]);
        assert_eq!(window.trimmed(), "{\"title\": \"Alpha Game\"}");

        let empty = ByteWindow::new();
        assert_eq!(empty.text(), "");
        assert_eq!(empty.trimmed(), "");
    }

    #[test]
    fn a_stream_over_the_cap_keeps_its_last_four_mib_cut_on_a_character_boundary() {
        let mut stream = "a".repeat(WINDOW_BYTES);
        stream.push_str(&"é".repeat(WINDOW_BYTES / 2 + 1));
        stream.push('z');
        let raw_cut = stream.len() - WINDOW_BYTES;
        assert!(
            !stream.is_char_boundary(raw_cut),
            "the raw cut must fall inside an é"
        );
        let cut = (raw_cut..).find(|i| stream.is_char_boundary(*i)).unwrap();
        let want = &stream[cut..];
        assert!(want.len() <= WINDOW_BYTES && want.len() >= WINDOW_BYTES - 3);
        assert!(want.ends_with('z'));

        // Reads of 64 KiB and of 1000 bytes, each cut at the next character boundary.
        let sized = |size: usize| {
            let mut reads = Vec::new();
            let mut start = 0;
            while start < stream.len() {
                let mut end = (start + size).min(stream.len());
                while !stream.is_char_boundary(end) {
                    end += 1;
                }
                reads.push(&stream[start..end]);
                start = end;
            }
            reads
        };
        let largest = |reads: &[&str]| reads.iter().map(|r| r.len()).max().unwrap();
        for reads in [vec![stream.as_str()], sized(64 * 1024), sized(1000)] {
            let window = window_of(&reads);
            assert_eq!(window.text(), want);
            assert!(
                window.held_bytes() <= WINDOW_BYTES + largest(&reads),
                "held {} bytes",
                window.held_bytes()
            );
        }
        // The filler is gone from memory, not only from the answer.
        assert!(window_of(&sized(64 * 1024)).held_bytes() < stream.len() - WINDOW_BYTES / 2);
    }

    #[test]
    fn a_disabled_or_refused_target_is_dropped_and_rotation_goes_on_the_first_batch_only() {
        let hand = |kind: &str, disabled: bool, rotate: bool| LogHandOff {
            target: FrameTarget {
                kind: kind.to_string(),
                app_name: None,
                runner: (kind == "runner").then(|| "legendary".to_string()),
                log_type: None,
            },
            disabled,
            rotate,
        };
        let mut targets = LogTargets::resolve(vec![
            hand("runner", true, true),
            hand("runner", false, true),
            hand("bogus", false, true),
        ]);
        assert_eq!(targets.len(), 1);
        let raw = |_: usize| vec![gamelib_log::Entry::Raw("x".to_string())];
        let first = targets.batches(raw);
        let second = targets.batches(raw);
        assert!(first[0].rotate);
        assert!(!second[0].rotate);
    }
}
