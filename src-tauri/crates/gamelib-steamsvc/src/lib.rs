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
//!
//! # 90.2 gate item to golden (D-03, D-12)
//!
//! Phase 90 has no live gate: its defects would surface in Phase 90.2's operator gate (`90.2-HUMAN-UAT.md`,
//! six items). When a gate item fails, check the goldens below first. They live under
//! `tests/fixtures/golden/<family>/<case>.json`, and every case file carries a `tag` (the group the table
//! names), so `grep -l '"tag": "<tag>"' tests/fixtures/golden/*/*.json` lists a group. A family's own
//! `golden_<family>.rs` replays it; each family's `MANIFEST.json` pins its case count.
//!
//! | Gate item | Check first | Family, tag and case ids |
//! | --- | --- | --- |
//! | 1. Refresh mid-install, launch, uninstall | an explicit Refresh while an install is in flight; the guided client setup it can open | `refresh` tagged `refresh-during-install`: `refresh--install-in-flight`, `refresh--granted-cm-one-native`. `client_setup` tagged `refresh-during-install` (22 cases): `client_setup--needs-install-darwin`, `client_setup--needs-launch-linux`, `client_setup--guided-win32`, `client_setup--ready-darwin`. The refresh trigger that arms a Refresh: `trigger` tagged `refresh-during-install`: `trigger--origin-action-icons-refresh-button`, `trigger--runner-steam-arms`, `trigger--consume-twice-grant-then-null` |
//! | 2. Update badge | a pending update survives a Refresh and a restart: the metadata apply | `refresh` tagged `update-badge`: `refresh--metadata-changed-by-ts-before-apply-skipped`, `refresh--metadata-new-appid-written-by-ts-skipped`, `refresh--metadata-rewritten-equal-still-applied` |
//! | 3. Upgrade and crash survival | the sign-in surviving the 88 to 90.2 upgrade and a `kill -9`, with no Keychain prompt; a Refresh deferred at boot | `probe` tagged `crash-boot-reconcile` (7 cases): `probe--signed-in-present-is-healthy`, `probe--signed-in-absent-is-expired`, `probe--signed-in-unreadable-timeout-is-unknown`. `session` tagged `crash-boot-reconcile`: `session--shutdown-during-logon`, `session--shutting-down`, `session--token-absent-sets-credentials-missing`, `session--token-unreadable-timeout`. `refresh` tagged `crash-boot-reconcile`: `refresh--deferred-no-grant-no-session` |
//! | 5. Sign-in | sign-out then QR, sign-out then credentials plus SteamGuard, and no Keychain prompt on either | `token` (27 cases): `token--absent-read`, `token--concurrent-readers-one-read`, `token--epoch-invalidation-drops-inflight`. `trigger` tagged `sign-in`: `trigger--note-login-sets-label`, `trigger--boot-probe-note-does-not-grant-logon`, `trigger--note-boot-probe-sets-label`. `signin_qr` (21 cases): `signin_qr--start-poll-done`, `signin_qr--superseded-by-newer`, `signin_qr--signout-during-finalise`. `signin_credentials` (26 cases): `signin_credentials--guard-required-device`, `signin_credentials--guard-wrong-code-65`, `signin_credentials--guard-done-finalises`. `signout`: `signout--signed-in-with-lease`, `signout--then-acquire-refused`, `signout--clear-token-fails`. `session` tagged `sign-in`: `session--acquire-ok-healthy`, `session--not-signed-in`, `session--logon-rejected-credential`, `session--signout-during-logon` |
//! | 6. Redeem errors | an already-owned key and an invalid key each give the right message | `redeem` tagged `redeem-errors` (23 cases): `redeem--already-owned`, `redeem--invalid-key`, `redeem--on-cooldown`, `redeem--region-locked`, `redeem--ambiguous-verified-new-package` |
//!
//! Item 4 (Mac Steam adoption and restart-on-Play) is 90.2's own code, not a Phase 90 golden; the `refresh`
//! cases tagged `mac-steam-managed` (for example `refresh--mac-steam-fallback-not-logged-on`) cover only the
//! Refresh's use of the Mac Steam owned-apps source. A case tagged `none` has no gate item.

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
