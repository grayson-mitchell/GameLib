//! The legendary output parsers, pure and chunk-aware: no spawn, no clock, no environment, no file. Each module
//! is replayed against the recorded goldens and the real captured transcripts (`tests/golden_*.rs`,
//! `tests/transcripts.rs`).
//!
//! - [`progress`]: the chunk-stateful install and update progress parser;
//! - [`js`]: the JavaScript number and text semantics the parsers copy.

pub mod js;
pub mod progress;
