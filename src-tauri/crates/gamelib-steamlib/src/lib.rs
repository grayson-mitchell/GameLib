//! The Steam library state owner (Phase 89, STM-01, D-03).
//!
//! # Design record
//!
//! One Rust owner holds the Steam library: the entries the renderer shows, the order they are written
//! in, and the one `rev` counter that orders every change. The polls (`gamelib-steampoll`) feed it in
//! process; it never feeds them. Nothing depends on this crate except the shell.
//!
//! ## The four field groups (D-10)
//!
//! An entry is one object, and each key has exactly one writer group:
//!
//! - **install**: `is_installed` and `install` (`install_path`, `install_size`, `platform`, `version`;
//!   `install: {}` on a full uninstall). Written only by `install_set`, `install_clear`,
//!   `install_survivor` and `bridge_uninstalled` (`groups.rs`).
//! - **resume**: the `install.steamResume*` breadcrumb keys. A later plan.
//! - **owner_meta**: titles, art, store facts. A later plan.
//! - **mac_arch**: the Mach-O verdict (`mac_arch.rs`: `apply_mac_arch_verdict`, `seed_known_fix`), also written
//!   into `steam_metadata` as sub-keys.
//!
//! A group op touches no key outside its group. The install ops replace the whole `install` object, as
//! the TS `{...existing, is_installed, install: {...}}` does, so the resume keys inside it go with it.
//!
//! ## The owner (`owner.rs`)
//!
//! A mutex-guarded [`owner::Owner`]. Entries are held as ordered [`gamelib_store::json::Json`] objects
//! and edited with `Obj::insert_js`, never as `serde_json::Value` or a serde struct, because key order is
//! part of the bytes of `steam_library.json`. The map of entries is insertion ordered (an `IndexMap`),
//! not an `Obj`, because an `Obj` would sort the integer-like appIds the way a JS object does and the TS
//! holds a `Map`. An op mutates under the lock, bumps `rev`, and appends its effects (a frontend emit, a
//! notification) to a queue under that same lock; one drainer delivers them in order after the lock is
//! released. Nothing is written to disk and nothing is emitted while the lock is held.
//!
//! ## Persistence (`persist.rs`, D-12)
//!
//! A change marks the store dirty. A 300 ms trailing window with a 2 s maximum wait writes
//! `steam_library` once, through `CacheView::set("games", ...)`, so `__timestamp.games` and the version
//! envelope are byte-identical to what the TS wrote. [`persist::PersistClass`] chooses per op:
//! `Immediate` writes before the op returns (the resume breadcrumb start), `Coalesced` joins the window,
//! `Skip` pushes to the renderer without persisting (the TS sites that do the same). A pending write
//! holds a `gamelib_core::shutdown::global()` registrant until it lands, and `Owner::flush(bound)` is the
//! exit drain: it writes within the bound it is handed.
//!
//! A string longer than 4096 code points is truncated at a char boundary, never rejected (D-08): a
//! corrupt ACF must still move install state.
//!
//! Plan 89-21 completes this record.

pub mod dispatch;
pub mod entry;
pub mod groups;
pub mod mac_arch;
pub mod metadata;
pub mod mirror;
pub mod owner;
pub mod persist;
pub mod reconcile;
pub mod refresh;
pub mod runs;
pub mod session;
pub mod sink;
pub mod updates;
