//! Tauri-free Steam services (Phase 90, STM-02).
//!
//! Layering (D-17): this crate sits above `gamelib-steamcm` (the CM client), `gamelib-steamlib` (the 89
//! library owner), `gamelib-steampoll`, `gamelib-steamfiles`, `gamelib-store`, `gamelib-knownfix`,
//! `gamelib-core` and `gamelib-proc`. It calls them and they never call it. Nothing depends on it except
//! the shell. It has no `tauri` and no `keyring` dependency and reads no environment variable: the secret
//! store, the config document, the emitter and the process spawner are the ports in [`ports`].
//!
//! Shutdown contract (D-19): the crate holds no runtime of its own and spawns only the sign-in's detached work
//! (the background finalise and the fire-and-forget flow cancels, see [`signin`]), each holding a shutdown
//! registrant while in flight and stopping on the shutdown token. Every CM call is
//! awaited through `gamelib_steamcm::asyncapi`, which runs on the steamcm runtime, so a native handler on
//! a tokio thread never blocks a worker. The shell's rustInvoke handlers (plain worker threads) drive a
//! services future with the steamcm facade's thread-side driver, never from this crate. Work that must finish before exit holds a
//! `gamelib_core::shutdown::global()` registrant and fits the one exit budget.
//!
//! One module per concern. Each is filled by the plan named in its own doc, so no plan edits another's
//! file; the services assembly (`services`, the install/current slot) is the shell plan's (90-14).

pub mod client_setup;
pub mod cm;
pub mod configure;
pub mod ports;
pub mod probe;
pub mod redeem;
pub mod refresh;
pub mod refresh_inputs;
pub mod services;
pub mod session;
pub mod signin;
pub mod token;
pub mod trigger;
