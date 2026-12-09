//! The bridge install op (Phase 95.2, STM-03): the Rust twin of `installBridgeGame`
//! (`gameInstallBridge.ts`), built part by part. 95.2-03 lands the two pure derivations the op needs
//! ([`root`]); the op and its other parts land in 95.2-05 to 95.2-10 (D-03).

/// The game's install root from the resolved exe, and the bridge mode from the DRM signal (95.2-03).
pub mod root;
