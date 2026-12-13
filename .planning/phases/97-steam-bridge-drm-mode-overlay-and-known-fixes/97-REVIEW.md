---
phase: 97-steam-bridge-drm-mode-overlay-and-known-fixes
reviewed: 2026-12-13T00:00:00Z
depth: standard
files_reviewed: 53
files_reviewed_list:
  - src-tauri/Cargo.lock
  - src-tauri/crates/gamelib-steambridge/Cargo.toml
  - src-tauri/crates/gamelib-steambridge/src/bottled/provision.rs
  - src-tauri/crates/gamelib-steambridge/src/head/connectivity.rs
  - src-tauri/crates/gamelib-steambridge/src/head/engine.rs
  - src-tauri/crates/gamelib-steambridge/src/head/input.rs
  - src-tauri/crates/gamelib-steambridge/src/head/known_fixes.rs
  - src-tauri/crates/gamelib-steambridge/src/head/mod.rs
  - src-tauri/crates/gamelib-steambridge/src/head/notices.rs
  - src-tauri/crates/gamelib-steambridge/src/head/ports.rs
  - src-tauri/crates/gamelib-steambridge/src/head/prod.rs
  - src-tauri/crates/gamelib-steambridge/src/head/run.rs
  - src-tauri/crates/gamelib-steambridge/src/head/settings.rs
  - src-tauri/crates/gamelib-steambridge/src/head/wine_log.rs
  - src-tauri/crates/gamelib-steambridge/src/lib.rs
  - src-tauri/crates/gamelib-steambridge/src/prod.rs
  - src-tauri/crates/gamelib-steambridge/src/session/launch.rs
  - src-tauri/crates/gamelib-steambridge/src/session/mod.rs
  - src-tauri/crates/gamelib-steambridge/src/session/ops.rs
  - src-tauri/crates/gamelib-steambridge/src/verdict.rs
  - src-tauri/crates/gamelib-steambridge/tests/common/mod.rs
  - src-tauri/crates/gamelib-steambridge/tests/gate_tags.rs
  - src-tauri/crates/gamelib-steambridge/tests/golden_known_fixes.rs
  - src-tauri/crates/gamelib-steambridge/tests/golden_launch_head.rs
  - src-tauri/crates/gamelib-steambridge/tests/golden_notices.rs
  - src-tauri/crates/gamelib-steambridge/tests/golden_verdict.rs
  - src-tauri/crates/gamelib-steambridge/tests/head_engine.rs
  - src-tauri/crates/gamelib-steambridge/tests/head_engine/scenarios.rs
  - src-tauri/crates/gamelib-steambridge/tests/head_log_hygiene.rs
  - src-tauri/crates/gamelib-steambridge/tests/head_ports/mod.rs
  - src-tauri/crates/gamelib-steambridge/tests/head_rig/mod.rs
  - src-tauri/crates/gamelib-steambridge/tests/shutdown_head.rs
  - src-tauri/crates/gamelib-steamlaunch/src/direct.rs
  - src-tauri/crates/gamelib-steamlaunch/src/prod.rs
  - src-tauri/crates/gamelib-steamlaunch/src/route.rs
  - src-tauri/crates/gamelib-steamlaunch/tests/bottled_no_widening.rs
  - src-tauri/crates/gamelib-steamlaunch/tests/common/mod.rs
  - src-tauri/crates/gamelib-steamlaunch/tests/golden_direct_bridge_verdict.rs
  - src-tauri/crates/gamelib-steamlaunch/tests/golden_direct_launch.rs
  - src-tauri/crates/gamelib-steamlaunch/tests/golden_install_route.rs
  - src-tauri/crates/gamelib-steamlaunch/tests/golden_route.rs
  - src-tauri/src/steambridge_dispatch.rs
  - src/backend/__tests__/engineWineShimSchedule.test.ts
  - src/backend/__tests__/launchPortComplete.test.ts
  - src/backend/__tests__/oracle/steamBridgeDirectVerdict.oracle.test.ts
  - src/backend/__tests__/oracle/steamBridgeKnownFixes.oracle.test.ts
  - src/backend/__tests__/oracle/steamBridgeLaunchHead.oracle.test.ts
  - src/backend/__tests__/oracle/steamBridgeNotices.oracle.test.ts
  - src/backend/__tests__/steamBridgeInstallPortComplete.test.ts
  - src/backend/__tests__/steamLaunchShimSchedule.test.ts
  - src/backend/__tests__/steamServicesShimSchedule.test.ts
  - src/backend/testUtils/steamBridgeOracle/harness.ts
  - src/backend/testUtils/steamBridgeOracle/headRig.ts
findings:
  critical: 1
  warning: 5
  info: 3
  total: 9
  necessity: 0
status: issues_found
---

# Phase 97: Code Review Report

**Reviewed:** 2026-12-13
**Depth:** standard
**Files Reviewed:** 53

## Summary

The new `head/*` modules, the route/direct changes and the live-path hardening (`within_paths`, `O_NOFOLLOW`, `clear_scan_verdict` and
friends) were read in full or by diff against `2a1f4218d0` (the last commit before Phase 97). `cargo test -p gamelib-steambridge --lib head::`
passes (101 tests). Time went mainly into the head's cancellation paths, `getifaddrs`, wine-log and runInPrefix containment, and the
parts of Phase 97 that are NOT dark, since `launch_op` and `BoundedWineLog` run live today.

The most important result is that one change in the live `steambridge_launch` op (the new `within_paths` prefix check) looks like it will
refuse every real TypeScript-built TCP launch on macOS. The rest are semantic gaps against the TypeScript the port claims to reproduce
(`getifaddrs` interface filtering, the fresh-offline hook), a defense-in-depth bypass in the in-process head, and a few smaller issues.
Containment code (`is_confined_wine_log`, `contained_in_install_root`, `BoundedWineLog::open`) held up under review. The golden JSON
fixtures were not reviewed, as agreed. The TS oracle/test files were skimmed only (no skipped or `.only` tests found).

## Critical Issues

### CR-01: `within_paths` rejects the winePrefix every TypeScript-built launch carries

**File:** `src-tauri/crates/gamelib-steambridge/src/session/launch.rs:294-304` (called live from `src-tauri/crates/gamelib-steambridge/src/session/ops.rs:109`)
**Issue:** The live `steambridge_launch` op now answers `steambridge_launch:bad-args` when `settings.winePrefix` is non-empty and is not
exactly `bottle_dir(home, GameLibSteamBridge-<appId>)`. The TypeScript head builds the op's `settings` from
`stockBridgeBottleSettings` (`src/backend/storeManagers/steam/bridgeBottle.ts:149`), which is `{ ...config.getSettings(),
wineCrossoverBottle, wineVersion }`. `getSettings()` carries the global `winePrefix`, which defaults to `paths.sharedWinePrefix` on every
non-Windows platform (`src/backend/config.ts:286`, `config.ts:219-226`; the Rust twin does the same in
`gamelib-engine/src/config.rs:402-415`). `bridgeLaunchOp.ts:114` passes `settings` through untouched, and nothing else clears
`winePrefix` on the TCP arm (the only places that set it are the DRM `raw WINELOADER+WINEPREFIX` form and the winetricks copy in
`bridgeKnownFixes.ts`). So on macOS, where the bridge lives, the TypeScript path hands the op a non-empty, non-bottle prefix and is refused
before any session begins. The doc comment ("An empty `winePrefix` passes: the CrossOver arm names its bottle") shows the author assumed
the TCP arm sends an empty prefix, and the tests only exercise `""`, the bottle's own folder, and hostile values. No test builds
settings from a default global config, and the golden rig's settings have no `winePrefix`, so nothing in the suite would catch this.
The same stock composition in Rust (`head/settings.rs:108-118`, `stock_settings`) keeps the global `winePrefix` too, so the check will
also trip the Rust head once 97.3 wires it up (and the head's `ProdHeadOps::launch` currently skips the check, see WR-01).
**Fix:** Decide the prefix at the source rather than rejecting what both heads legitimately produce. Either make the check apply only
where it protects something (the CX_BOTTLE arms ignore `winePrefix`; reject only when the wine type is not `crossover`), or have both
stock-settings builders set `winePrefix` to the game's own bottle dir. For example in `head/settings.rs`:
```rust
fn stock_settings(source: &dyn SettingsSource, bottle: &str, global: &Value, home: &Path) -> Value {
    let mut settings = global.as_object().cloned().unwrap_or_default();
    settings.insert("wineCrossoverBottle".into(), Value::String(bottle.to_string()));
    settings.insert("winePrefix".into(), Value::String(bottle_dir(home, bottle).to_string_lossy().into_owned()));
    // ...
}
```
and add a launch-op test whose settings are built from the real default `winePrefix` (shared prefix), not `""`. Confirm against a live
macOS launch before merging, since this is the one change in the phase that executes today.

## Warnings

### WR-01: The in-process head launch bypasses the D-11 path confinement the op enforces

**File:** `src-tauri/crates/gamelib-steambridge/src/head/prod.rs:983-996` (compare `src-tauri/crates/gamelib-steambridge/src/session/ops.rs:105-111`)
**Issue:** `within_paths` (wine log confined to the two trace roots, prefix is the game's own bottle) is checked only in `launch_op`.
`ProdHeadOps::launch` calls `build_launch_input` (bounds only, via `decode_launch_input`) and then `session::launch::launch` directly, so
the Rust head never applies the confinement. `wine_log.rs`'s module doc states "the launch op refuses any other"; that is true of the
wire op and false of the path the head will use after the cutover. A wine-log path built from the overlay seam's `merge_for_launch`
(a `String` from a trait object) therefore reaches `BoundedWineLog::open` unchecked in the Rust-only flow.
**Fix:** Run the same check in the head's adapter, using the session context it already holds:
```rust
let Ok(input) = build_launch_input(&parts) else { return refused };
if !input.within_paths(&session.user_home, &session.app_folder) {
    return refused; // same fixed refusal as a bad-args decode
}
```
(Apply this together with the CR-01 fix, or the Rust head will start refusing its own stock settings.)

### WR-02: `read_interfaces` counts down interfaces as routable, unlike the `os.networkInterfaces` it replaces

**File:** `src-tauri/crates/gamelib-steambridge/src/head/prod.rs:292-319`
**Issue:** The doc says this reads interfaces "the call `os.networkInterfaces` makes", but libuv's `uv_interface_addresses` skips any
entry whose `ifa_flags` lack `IFF_UP` and `IFF_RUNNING` (`uv__ifaddr_exclude`). The Rust loop reads only `IFF_LOOPBACK`. An interface
that is administratively down or has no link but keeps a configured address (a static Ethernet address with the cable out, a VPN `utun`
that is down) now counts as routable, so the `no-interface` short-circuit that G25 exists for (an immediate, resolver-free refusal when
the network is off) is skipped and the check falls to DNS, which can end as `dns-timeout` = "not offline". That is a quiet loss of the
offline refusal and of the `on_fresh_offline` hook for exactly the "Wi-Fi switched off just before Play" case.
**Fix:**
```rust
let up = libc::IFF_UP as u32 | libc::IFF_RUNNING as u32;
if node.ifa_flags & up != up { continue; }
```
placed before the family match, with a unit test over a fabricated `ifaddrs` list (or a small pure helper taking `(flags, family, addr)`).

### WR-03: A fresh-offline finding permanently flips the engine's global online flag, with no re-probe

**File:** `src-tauri/crates/gamelib-steambridge/src/head/prod.rs:370-377`
**Issue:** The TypeScript hook was `recheckConnectivity`, which re-probes and corrects the monitor. Here `on_fresh_offline` just calls
`engine.set_online(false)`. That flag is not private to the head: `gamelib-wine` winetricks install skips when `!ctx.engine.is_online()`
(`winetricks/install.rs:112`), `dxmt.rs:123/385`, and `gamelib-launch` derives `offline_mode`, save sync and Epic prepare from it
(`prepare/launch.rs:203,413`, `funnel/run.rs:469,554,906`). The monitor only pushes `engine_set_online` on its own transitions
(`enginewine/engineOnline.ts`), so after a single false finding (both probe hosts failing DNS behind a filtering resolver, or a brief
`no-interface` blip) every launch, winetricks verb and save sync in the session behaves as offline until the next real connectivity
transition. A later fix-step in the same Play ("winetricks X did not install") is the first visible effect.
**Fix:** Do not write the shared flag from a point-in-time probe. Either leave `on_fresh_offline` a no-op that only logs (the monitor stays
the single writer), or make it trigger the monitor's own re-probe (an event the shell turns into the same recheck the TypeScript did) and
add a test that a fresh finding does not change `ctx.is_online()`.

### WR-04: `run` clears the running flag after the in-flight slot is released, so a back-to-back Play can have its flag clobbered

**File:** `src-tauri/crates/gamelib-steambridge/src/head/run.rs:300-302`
**Issue:** `slot.settle(outcome)` releases the app's table entry first (by design, so a later Play starts a fresh run), and only then does
`ctx.ops.set_running(app_id, ctx.ops.session_live(app_id))`. On the multi-threaded runtime a second Play for the same app can enter,
pass the gate and call `set_running(app_id, true)` in that window; run A's trailing `set_running(app_id, false)` (no session yet, so
`session_live` is false) then overwrites it. The effect is a stale "not running" flag for a run that is in progress, until the next
sync. The window is small but the ordering is the head's own doing, and nothing orders the two writes.
**Fix:** Settle the flag before releasing the slot, so the entry is held while the flag is written:
```rust
ctx.ops.set_running(app_id, ctx.ops.session_live(app_id));
slot.settle(outcome.clone());
outcome
```
(Joiners then read the outcome strictly after the flag is final.)

### WR-05: `bridge_direct_launch_verdict` swallows a probe panic into a cached-looking "applies" answer

**File:** `src-tauri/crates/gamelib-steamlaunch/src/direct.rs` (the `catch_unwind` in `bridge_direct_launch_verdict`, diff lines ~1045-1060)
**Issue:** `std::panic::catch_unwind(AssertUnwindSafe(|| compute_bridge(probes)))` turns any probe panic into
`Verdict::Applies { warning: Unknown }` and a log line that carries no panic text, no probe name and no app-specific cause. That is the
TypeScript's "a probe that throws is `unknown`", but a Rust panic is a defect (a poisoned lock, an indexing bug in a PE scan), and the
answer is indistinguishable from a legitimate "could not tell" `Unknown` (which the route treats as launchable). It also relies on
unwinding: the release profile has no `panic = "abort"` today, but the catch silently stops working if anyone adds it. Probes return
`Option`/enums for every expected failure, so the catch only ever hides bugs.
**Fix:** Drop `catch_unwind` and let probes report failure through their return values (they already do), or at minimum log the payload
(`downcast_ref::<&str>()`) and the probe that was running so the panic is attributable.

## Info

### IN-01: `HeadNoticeHost` grows without bound while 15 s expiry is unowned

**File:** `src-tauri/crates/gamelib-steambridge/src/head/prod.rs:1054-1103`
**Issue:** Already filed as a todo (no ack timer), noted only because every dialog (`dialog_with_toast`) inserts an `acks` entry that is
removed solely by `confirm`/`expire`; until 97.3 owns the timer, an unconfirmed notice leaves a boxed closure in the map per dialog for the
life of the process. Not a defect before cutover, but 97.3 must not ship without the owner. No action beyond making that a checklist item
in the 97.3 plan.
**Fix:** Add the `expire` caller to the 97.3 plan, or have `track_ack` cap the table (drop the oldest) as a backstop.

### IN-02: `is_steam_app_id` is re-implemented five times

**File:** `head/run.rs:321`, `head/prod.rs:510`, `head/settings.rs:47`, `head/notices.rs:25` (`log_id`), `head/wine_log.rs:57` (`all_digits`), plus `session/ops.rs:45`
**Issue:** Identical "one to ten ASCII digits" rule copied across the new modules (the constant `APP_ID_DIGITS_MAX` is also declared in
`run.rs` and `wine_log.rs`). A future change to the rule (for example an 11-digit id) has to be made in six places, and the confinement
check in `wine_log.rs` and the launch-input bound in `launch.rs` can silently diverge.
**Fix:** Export one `pub(crate) fn is_steam_app_id` (the engine already has `gamelib_engine::key::engine_key_for`), and use it everywhere.

### IN-03: `format_direct_launch_started_line` is dead and carries a path

**File:** `src-tauri/crates/gamelib-steambridge/src/head/notices.rs:579-594`
**Issue:** The function (and its path parameter) has no caller outside its tests: `run.rs` writes its own path-free line
(`"launch without Steam started for appId ..."`). It exists only to be golden-checked, but a pub helper that formats a user path into a
log line is a standing invitation for the next caller to reintroduce what T-28-04 forbids, which is exactly what the head otherwise
documents avoiding.
**Fix:** Delete it (and its test), or make it path-free and use it from `run.rs` so one function owns the line.

---

_Reviewed: 2026-12-13_
_Reviewer: Claude (gsd-code-reviewer)_
_Depth: standard_
