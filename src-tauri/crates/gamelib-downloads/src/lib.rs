//! GameLib's download manager (Phase 93, STO-04), Tauri-free.
//!
//! The crate owns the queue and the finished history. Persisted elements stay ordered
//! [`gamelib_store::json::Json`] from load to save, so a key this build does not know (one a newer
//! build or the old TypeScript wrote) survives a round trip in its place (D-13, FND-06): `store` is
//! the persisted row, `element` reads and writes one element, `finished` is the list rules,
//! `watchdog` is the no-progress bound on a run, `run` is what running one element does and
//! `notify` is what the user is told when it has ended.
//! `actor` is the queue itself, `handle` is what the shell holds of it, and `ports` is everything the crate asks of the shell, so it
//! depends on no runner crate and not on `tauri`.

pub mod actor;
pub mod element;
pub mod finished;
pub mod handle;
pub mod notify;
pub mod ports;
pub mod run;
pub mod store;
pub mod watchdog;
