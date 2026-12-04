//! Tauri-free Steam launch, stop, launch watch, direct launch, Mac Steam adoption and the route verdict
//! (Phase 90.2, STM-02).
//!
//! What moved here: the TypeScript Steam launch path that ran in the sidecar (the route verdict and
//! the two interim route shells, metadata and platform capture, the Play dispatch, the per-launch
//! watch, Stop for Steam-launched games, the Mac-native direct launch and Mac Steam adoption with
//! restart-on-Play). The crate calls the 89 owner (`gamelib-steamlib`), the install crate
//! (`gamelib-steaminstall`), the launch funnel's flights (`gamelib-launch`), the poll crate
//! (`gamelib-steampoll`) and the CM client (`gamelib-steamcm`) directly; none of them calls back, it
//! never calls TypeScript, and nothing but the shell depends on this one (D-04, D-17).
//!
//! Processes (D-19). Every spawn goes through the [`ports::ProcSpawn`] port with a `gamelib_proc`
//! `SpawnClass`: `Helper` for `open -g`, `ps`, PowerShell, `reg`, `taskkill` and the Steam relaunch,
//! `Game` only for the Mac-native direct launch, which must outlive GameLib. The only kill is
//! [`ports::StampedKill`], one pid at a time against the start stamp it was found with; no port exposes
//! a raw kill or a process group. Every long op takes a Shutdown registrant and races the shutdown
//! token, so exit never waits on it past the one budget.
//!
//! Secret hygiene (T-28-04): no refresh token, depot key or account name is ever logged or formatted
//! into an error. Errors carry fixed codes; no port trait derives `Debug`.
//!
//! Every module is declared here now, each with the 90.2 plan that fills it, so no later plan edits
//! this file (bar 90.2-27's closing gate-map doc comment), `Cargo.toml` or `ports.rs`.

// Mac Steam adoption and restart-on-Play (90.2-13).
pub mod adoption;
// The context the shell builds per op (90.2-20).
pub mod ctx;
// The Mac-native direct launch and its v4 cache (90.2-12).
pub mod direct;
// Metadata and platform capture (90.2-09).
pub mod enrich;
// The install route (90.2-18).
pub mod install_route;
// The Mach-O probes (90.2-12).
pub mod macho;
// The op dispatcher (90.2-20).
pub mod ops;
// The Play dispatch (90.2-17).
pub mod play;
// The ports every op runs against and the `LaunchCtx` that bundles them (90.2-05).
pub mod ports;
// The process scan Stop reads (90.2-11).
pub mod procscan;
// The Tauri-free production port implementations (90.2-05; 90.2-11 and 90.2-17 wire two methods).
pub mod prod;
// The route verdict (90.2-15).
pub mod route;
// The bridge shim export tables (90.2-08).
pub mod shim_tables;
// Stop for Steam-launched games (90.2-11).
pub mod stop;
// The uninstall route (90.2-18).
pub mod uninstall_route;
// The update route (90.2-18).
pub mod update_route;
// The per-launch watch (90.2-10).
pub mod watch;
