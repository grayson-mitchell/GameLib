//! The sign-in probe's state (Phase 92.2, D-22): the per-store session epochs, the verdict decide table and the
//! outcomes store, each replaying the TypeScript goldens recorded by 92.2-05.
//!
//! A Tauri-free leaf crate. The persisted `expired` / `credentialsMissing` flags are written through [`FlagStore`]
//! and the frames go through `gamelib_core::FrontendEmitter`, so the shell wires the real stores in 92.3.
//!
//! The epochs, verdict and outcomes are plain memory behind short-held `std::sync::Mutex` guards, none of them held across
//! an await. The pass ([`pass`]) is the one place with timers and tasks: a bounded sleep per probe and per signed-in read
//! ([`SIGN_IN_PROBE_BOUND_MS`]), dropped with it, and two `tokio::spawn` tasks (the owner loop and the seed watcher), each
//! ended by the shutdown token; a running pass holds a `gamelib_core::shutdown` Registrant. No watcher, socket or child
//! lives here. Dependencies: `gamelib-core`, serde, serde_json, tokio and futures-util.

pub mod epochs;
pub mod outcomes;
pub mod pass;
pub mod source;
pub mod store;
pub mod verdict;

pub use epochs::Epochs;
pub use outcomes::{Outcomes, SIGN_IN_PROBE_OUTCOMES_CHANNEL};
pub use pass::{bounded_probe, run_pass, Pass, PassDeps, SIGN_IN_PROBE_BOUND_MS};
pub use source::{ProbeAnswer, SourceError, VerdictSource};
pub use store::{FlagStore, SignInProbeOutcome, SignInStore, VerdictStore};
pub use verdict::{apply_verdict, apply_verdict_then, flag_key, SignInVerdict};
