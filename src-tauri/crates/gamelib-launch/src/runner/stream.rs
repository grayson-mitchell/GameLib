//! What the runner writes to and reads from while a child runs: the log hand-off (the caller's log
//! writers, as typed targets), the log sink they go through, the output sink a caller that watches the
//! stream is given, and the windows a result is built from: the byte window callRunner keeps (the last 512 KiB
//! of each stream as written, quick 261129-adt) and the 50-chunk window spawnAsync and runWineCommand still
//! keep (88.2-07, D-02, D-30 interim; quick 261129-adr). Both are joined with nothing and trimmed once.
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

/// How many bytes of each stream a callRunner result keeps. The result travels back to the sidecar as one
/// JSON line on the unbounded `launch_runner_call` channel, and the sidecar drops a line over its 10 MiB
/// `MAX_LINE_LENGTH` with no answer; a control byte serialises as six characters, so two windows come to at
/// most 6 MiB, which fits (50 reads of 64 KiB per stream did not).
pub const WINDOW_BYTES: usize = 512 * 1024;

/// What callRunner's result is built from: the last [`WINDOW_BYTES`] of a stream exactly as the child wrote
/// it, whatever the pipe's read boundaries (quick 261129-adt). The tail starts at the first UTF-8 character
/// boundary at or after `len - cap`, so a character is never split, and it does not snap to a line start, so
/// the same text always gives the same window. Nothing is inserted between reads. A result trims the tail
/// once ([`ByteWindow::trimmed_text`]).
#[derive(Debug)]
pub struct ByteWindow {
    buf: String,
    cap: usize,
}

impl Default for ByteWindow {
    fn default() -> ByteWindow {
        ByteWindow::new()
    }
}

impl ByteWindow {
    pub fn new() -> ByteWindow {
        ByteWindow::with_cap(WINDOW_BYTES)
    }

    /// A window of `cap` bytes (at least 1); a test's small cap.
    pub fn with_cap(cap: usize) -> ByteWindow {
        ByteWindow {
            buf: String::new(),
            cap: cap.max(1),
        }
    }

    /// Appends `chunk`. Once the buffer passes twice the cap the front is dropped down to the tail, so memory
    /// stays under 2 x cap and the drop is amortised (a drop on every push would move up to a cap per chunk).
    pub fn push(&mut self, chunk: &str) {
        self.buf.push_str(chunk);
        if self.buf.len() > 2 * self.cap {
            let from = self.tail_start();
            self.buf.drain(..from);
        }
    }

    fn tail_start(&self) -> usize {
        let mut from = self.buf.len().saturating_sub(self.cap);
        while !self.buf.is_char_boundary(from) {
            from += 1;
        }
        from
    }

    /// The last `cap` bytes of the stream, cut forward to a character boundary.
    pub fn text(&self) -> &str {
        &self.buf[self.tail_start()..]
    }

    /// [`ByteWindow::text`] trimmed once at both ends by the whitespace JavaScript's `trim` strips: a
    /// result's text (quick 261129-adr).
    pub fn trimmed_text(&self) -> String {
        self.text().trim_matches(is_js_space).to_string()
    }

    pub fn is_empty(&self) -> bool {
        self.buf.is_empty()
    }
}

/// How many chunks a spawnAsync or runWineCommand result keeps. They still count chunks, not bytes; the todo
/// `2026-11-29-spawn-async-and-wine-command-results-count-chunks-not-bytes` tracks the move to [`ByteWindow`].
pub const WINDOW_CHUNKS: usize = 50;

/// `memoryLog`: the last [`WINDOW_CHUNKS`] chunks, each as the pipe delivered it (a chunk, not a line and
/// not a byte count; a chunk may be multi-line, and a run that writes more than 64 KiB in one read keeps
/// all of it). A result trims the joined text once ([`ChunkWindow::trimmed_text`]), never each chunk.
/// callRunner no longer uses it (see [`ByteWindow`]).
#[derive(Debug, Default)]
pub struct ChunkWindow {
    chunks: VecDeque<String>,
}

impl ChunkWindow {
    pub fn new() -> ChunkWindow {
        ChunkWindow::default()
    }

    /// Keeps `chunk` as is.
    pub fn push_raw(&mut self, chunk: &str) {
        self.chunks.push_back(chunk.to_string());
        if self.chunks.len() > WINDOW_CHUNKS {
            self.chunks.pop_front();
        }
    }

    /// The window oldest first, joined with nothing, then trimmed once at both ends by the whitespace
    /// JavaScript's `trim` strips. This is a result's text: a token a pipe cut in two reads is whole
    /// again, and the line breaks between reads are kept (quick 261129-adr).
    pub fn trimmed_text(&self) -> String {
        self.join("").trim_matches(is_js_space).to_string()
    }

    /// The window oldest first, joined by `separator`.
    pub fn join(&self, separator: &str) -> String {
        self.chunks
            .iter()
            .map(String::as_str)
            .collect::<Vec<_>>()
            .join(separator)
    }

    pub fn len(&self) -> usize {
        self.chunks.len()
    }

    pub fn is_empty(&self) -> bool {
        self.chunks.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_window_keeps_the_last_fifty_chunks_oldest_first() {
        let mut window = ChunkWindow::new();
        for i in 0..60 {
            window.push_raw(&i.to_string());
        }
        assert_eq!(window.len(), 50);
        assert!(window.join(",").starts_with("10,11,"));
        assert!(window.join(",").ends_with(",59"));
    }

    #[test]
    fn a_token_split_across_chunks_is_whole_again_in_the_trimmed_text() {
        let mut window = ChunkWindow::new();
        window.push_raw("{\"t\": \"Alpha ");
        window.push_raw("Game\"}\n");
        assert_eq!(window.trimmed_text(), "{\"t\": \"Alpha Game\"}");
    }

    #[test]
    fn the_trimmed_text_trims_the_js_set_once_at_the_two_ends_only() {
        let mut window = ChunkWindow::new();
        window.push_raw("\u{FEFF} a\n");
        window.push_raw("\n");
        window.push_raw("b \u{0085}");
        assert_eq!(window.len(), 3);
        // U+FEFF is JS whitespace, U+0085 is not; the inside of the text is not touched.
        assert_eq!(window.trimmed_text(), "a\n\nb \u{0085}");
    }

    #[test]
    fn the_byte_window_cap_is_512_kib() {
        assert_eq!(WINDOW_BYTES, 524_288);
    }

    #[test]
    fn the_byte_window_gives_one_answer_however_the_reads_cut_the_stream() {
        let line = "plain \u{e9}t\u{e9} \u{1f600} done\n";
        let full = line.repeat(8);
        let cap = 64;
        let from = (full.len() - cap..)
            .find(|i| full.is_char_boundary(*i))
            .unwrap();
        let want = &full[from..];

        let run = |chunks: Vec<String>| {
            let mut window = ByteWindow::with_cap(cap);
            for chunk in &chunks {
                window.push(chunk);
            }
            window.text().to_string()
        };
        let chars: Vec<String> = full.chars().map(String::from).collect();
        let sevens: Vec<String> = full
            .chars()
            .collect::<Vec<_>>()
            .chunks(7)
            .map(|c| c.iter().collect())
            .collect();
        let lines: Vec<String> = full.split_inclusive('\n').map(String::from).collect();
        assert_eq!(run(vec![full.clone()]), want);
        assert_eq!(run(chars), want);
        assert_eq!(run(sevens), want);
        assert_eq!(run(lines), want);
    }

    #[test]
    fn sixty_progress_reads_under_the_cap_are_all_kept() {
        let mut window = ByteWindow::new();
        let mut written = String::new();
        for i in 0..60 {
            let line =
                format!("[DLManager] INFO: = Progress: {i}% ({i}/60), Running for 00:00:{i:02}\n");
            window.push(&line);
            written.push_str(&line);
        }
        assert_eq!(window.text(), written);
        assert!(window
            .text()
            .starts_with("[DLManager] INFO: = Progress: 0%"));
    }

    #[test]
    fn a_cut_inside_a_character_drops_the_whole_character() {
        let mut window = ByteWindow::with_cap(5);
        window.push("x\u{e9}1234");
        assert_eq!("x\u{e9}1234".len(), 7);
        assert_eq!(window.text(), "1234");
    }

    #[test]
    fn the_byte_window_memory_stays_under_twice_the_cap() {
        let mut window = ByteWindow::with_cap(16);
        let mut written = String::new();
        for _ in 0..1000 {
            window.push("abc\n");
            written.push_str("abc\n");
            assert!(window.buf.len() <= 32, "{}", window.buf.len());
            assert!(window.text().len() <= 16);
            assert!(written.ends_with(window.text()));
        }
        let long = "0123456789".repeat(10);
        window.push(&long);
        written.push_str(&long);
        assert!(window.buf.len() <= 32);
        assert!(window.text().len() <= 16);
        assert!(written.ends_with(window.text()));
    }

    #[test]
    fn an_empty_push_changes_nothing_and_a_new_byte_window_is_empty() {
        let mut window = ByteWindow::with_cap(8);
        assert!(window.is_empty());
        assert_eq!(window.text(), "");
        window.push("");
        assert!(window.is_empty());
        window.push("abc");
        window.push("");
        assert_eq!(window.text(), "abc");
        assert_eq!(window.trimmed_text(), "abc");
    }

    #[test]
    fn the_byte_window_trims_the_js_set_once_at_the_two_ends() {
        let mut window = ByteWindow::new();
        window.push("\u{FEFF} a\n");
        window.push("\nb \u{0085}\n");
        assert_eq!(window.trimmed_text(), "a\n\nb \u{0085}");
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
