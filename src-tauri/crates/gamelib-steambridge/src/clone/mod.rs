//! The bridge's one clone core (Phase 97.1, D-07).
//!
//! The bridge runs a game under a clone of the installed CrossOver, and the DRM mode and the overlay each used to
//! carry their own copy of that clone's machinery in TypeScript. D-07 makes it one core in this module, with the two
//! modes as policies over it: the DRM policy patches the clone's `ntdll.dll` (this plan) and launches the game under
//! it; the overlay policy (97.2) injects the overlay shim. The core is filled plan by plan in 97.1, held at every step
//! to goldens recorded from the TypeScript (record before port, 95 D-03). From 97.1-05 on the DRM and overlay policies
//! are stated once, here, rather than once per mode.
//!
//! Built dark (D-13): nothing calls any of this live until the 97.3 cutover. The installed CrossOver is only read
//! (D-07): every write goes to a clone GameLib owns, never into `CrossOver.app`.
//!
//! Submodules:
//! - [`patch_table`] (97.1-01): the pinned ntdll patch rows, which are also the CrossOver allowlist (D-08), and the
//!   lookup that answers a row only for a listed build and its clean hash.
//! - [`ntdll_patch`] (97.1-01): the pure ntdll detour applier, bytes in and bytes out.

pub mod ntdll_patch;
pub mod patch_table;
