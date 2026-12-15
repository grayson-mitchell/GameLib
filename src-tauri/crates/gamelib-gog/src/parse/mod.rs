//! The gogdl output parsers, pure and chunk-aware: no spawn, no clock, no environment, no file. Each module is
//! replayed against the recorded goldens and the real captured transcripts (`tests/golden_parsers.rs`,
//! `tests/output_transcripts.rs`).
//!
//! - [`progress`]: the chunk-stateful install and update progress parser and the resume fold;
//! - [`output`]: the one-shot parsers (auth, login, import, install info, save-sync timestamp, launch line);
//! - [`js`]: the JavaScript number and text semantics the parsers copy.

pub mod js;
pub mod output;
pub mod progress;
