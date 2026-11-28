//! The legendary output parsers, pure and chunk-aware: no spawn, no clock, no environment, no file. Each module
//! is replayed against the recorded goldens and the real captured transcripts (`tests/golden_*.rs`,
//! `tests/transcripts.rs`).
//!
//! - [`progress`]: the chunk-stateful install and update progress parser;
//! - [`classify`]: the sign-in status classifier and the launch-failure classifier, and the bounded capture
//!   they read;
//! - [`output`]: the one-shot checks the flows run over a finished command's output;
//! - [`js`]: the JavaScript number and text semantics the parsers copy.

pub mod classify;
pub mod js;
pub mod output;
pub mod progress;
