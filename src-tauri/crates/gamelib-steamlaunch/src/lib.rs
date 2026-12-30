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
//!
//! # Gate map: golden family to floor and replaying test (D-03, D-12)
//!
//! The TypeScript oracles (`src/backend/testUtils/steamLaunchOracle/`) recorded the deleted TS behaviour
//! under `tests/fixtures/golden/<family>/<case>.json`. Each family's `MANIFEST.json` pins its case count and
//! floor (the loader fails below the floor), and the test named here replays every case through this crate
//! against the scripted ports. When a `90.2-HUMAN-UAT.md` item fails, find the family below first; every
//! case carries a gate `tag`, so `grep -l '"tag": "<tag>"' tests/fixtures/golden/*/*.json` lists a group.
//!
//! | Family | Cases (floor) | Replayed by | What it pins |
//! | --- | --- | --- | --- |
//! | `route` | 105 (105) | `golden_route.rs`; the install and uninstall route steps again end to end by `golden_install_route.rs`; the loader's own checks by `golden_loader.rs` | the install, uninstall, launch and bridge route verdicts, metadata and platform capture at route time |
//! | `launch` | 30 (30) | `golden_launch.rs` | the Play dispatch: the joined flight, the adoption gate, launch without Steam, the bridge route and the launch URL |
//! | `launch_watch` | 23 (23) | `golden_launch_watch.rs` | the per-launch watch on posix, Linux and win32: the start window, the decide wait, cancel, the running claim |
//! | `stop` | 35 (35) | `golden_stop.rs` | Stop: the process scan, the stamped kill after the grace, the win32 close, the stop cascade |
//! | `direct_launch` | 43 (43) | `golden_direct_launch.rs` | the Mac-native direct launch: Mach-O probes, the v4 cache, the bridge hand-off |
//! | `adoption` | 59 (59) | `golden_adoption.rs`; the `install-tail` steps again end to end by `golden_install_route.rs` | Mac Steam adoption, the adoption tail, restart-on-Play, the unadopted uninstall |
//! | `enrich` | 25 (25) | `golden_enrich.rs` | metadata fetch and platform capture: the capture lock, the fetch slots, the known-fix seed |
//! | `update_route` | 19 (10) | `golden_update_route.rs` | the update route: native, bridge or neither, user or unattended, the opt-in DLC list |
//!
//! `tests/gate_tags.rs` walks every family on disk: each case's tag must be in the shared seven-word
//! vocabulary (read from the oracle harness's `GATE_TAGS`), each id must sit under its family's prefix
//! (`watch--`, `dl--` and `update--` for the three short ones), each family must carry a `MANIFEST.json`,
//! and the gate items `refresh-during-install` (13 cases: launch 6, launch_watch 5, route 2) and
//! `mac-steam-managed` (66: adoption 59, launch 4, route 3) must each hold at least five cases. The other
//! 260 cases are tagged `none`. `scripted_ports.rs` loads the families again to prove the scripted ports
//! answer what each recording asked of them.

// Mac Steam adoption and restart-on-Play (90.2-13).
pub mod adoption;
// The context the shell builds per op (90.2-20).
pub mod ctx;
// The Mac-native direct launch and its v4 cache (90.2-12).
pub mod direct;
// The needed libraries of a native Linux binary (quick 261229-vij).
pub mod elf;
// Steam's own prefix and Proton for a Windows game on Linux (quick 261229-vij).
pub mod proton;
// Metadata and platform capture (90.2-09).
pub mod enrich;
// The install route (90.2-18).
pub mod install_route;
// Launch without Steam for a game installed on Windows or Linux (quick 261229-vij).
pub mod installed;
// Why a watched launch ended with no game, and its notice (quick 261227-hqg).
pub mod launch_miss;
// The Mach-O probes (90.2-12).
pub mod macho;
// The op dispatcher (90.2-20).
pub mod ops;
// The Play dispatch (90.2-17).
pub mod play;
// The play time, read again after a game ends (quick 261230-tdo).
pub mod play_time;
// The ports every op runs against and the `LaunchCtx` that bundles them (90.2-05).
pub mod ports;
// The process scan Stop reads (90.2-11).
pub mod procscan;
// What a running watch keeps for the next start, and the boot step that follows a game again (quick 261231-fqv).
pub mod resume;
// The Tauri-free production port implementations (90.2-05; 90.2-11 and 90.2-17 wire two methods).
pub mod prod;
// The route verdict (90.2-15).
pub mod route;
// Steam's own game log: a Steam launch on macOS (90.5-15).
pub mod steam_log;
// The before and after scripts of a game GameLib starts itself (quick 261229-txd).
pub mod scripts;
// Stop for Steam-launched games (90.2-11).
pub mod stop;
// The uninstall route (90.2-18).
pub mod uninstall_route;
// The update route (90.2-18).
pub mod update_route;
pub mod user_args;
// The per-launch watch (90.2-10).
pub mod watch;
