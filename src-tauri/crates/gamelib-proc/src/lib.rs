//! gamelib-proc: how GameLib spawns, tracks and kills child processes (Phase 83, D-11, D-15).
//!
//! Tauri-free. `SpawnClass::Helper` children are tied to GameLib's life (own process group on
//! unix, own kill-on-close Job on Windows, registered in the `ChildSet` the exit path drains);
//! `SpawnClass::Game` children are the user's and outlive GameLib.

pub mod adopt;
pub mod children;
pub mod diag;
pub mod job;
pub mod kill_tree;
pub mod opened_app;
pub mod probe;
pub mod proto;
pub mod reaper;
pub mod runner;
pub mod spawn;
pub mod spec;

pub use adopt::{identify, snapshot_members, AdoptProof, Identity, Member};
pub use children::{global, ChildSet, HelperGuard};
pub use diag::set_diag_sink;
pub use gamelib_core::child_env::EnvBase;
pub use kill_tree::{
    kill_adopted_tree, signal_stamped_pid, terminate_stamped_pids, KillOutcome, StampedOutcome,
    StampedPid, StampedSignal,
};
pub use opened_app::end_opened_app;
pub use runner::ProcRunner;
pub use spawn::{
    spawn_first_detached, spawn_game, spawn_game_based, spawn_game_tracked,
    spawn_game_tracked_based, spawn_game_tracked_console, spawn_helper, spawn_helper_tokio,
    spawn_helper_tokio_based, spawn_helper_with_pipes, GameHandle, HelperPipes, SpawnClass,
};
pub use spec::SpecProcRunner;
