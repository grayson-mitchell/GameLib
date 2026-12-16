//! The sign-in probe's state (Phase 92.2, D-22): the per-store session epochs, the verdict decide table and the
//! outcomes store, each replaying the TypeScript goldens recorded by 92.2-05.
//!
//! A Tauri-free leaf crate. The persisted `expired` / `credentialsMissing` flags are written through [`FlagStore`]
//! and the frames go through `gamelib_core::FrontendEmitter`, so the shell wires the real stores in 92.3.
//!
//! No timer, watcher, socket or child lives here: plain memory behind short-held `std::sync::Mutex` guards, none of
//! them held across an await.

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
