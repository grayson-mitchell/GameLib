---
created: 2026-12-06T17:00:00.000Z
title: "A legendary/nile/GOG relaunch on an automatic fallback engine can meet the pre-flight probe's CrossOver wineserver: the Rust RF1 stop covers only a healthy CrossOver selection (RESOLVED 2026-12-06)"
area: launch
status: "RESOLVED 2026-12-06. Fixed in 9f3c298b6 (debug session rust-nonsteam-fallback-relaunch, .planning/debug/resolved/rust-nonsteam-fallback-relaunch.md). Not live-verified: an automatic fallback needs CrossOver expired or broken."
files:
  - src-tauri/crates/gamelib-engine/src/launch/step.rs (prepare_left_server_warm ~L491; its one call site ~L820 gates the RF1 kill_bottle_wineserver; FIXED in 9f3c298b6 by probe_left_server_for_fallback, OR-ed in at that call site; listed for reference only)
  - src-tauri/crates/gamelib-engine/src/bottles/switch.rs (prepare_body: a same-engine launch returns prepared(false) at ~L566-578 with no kill; kill_previous ~L302 runs only on a real change; unchanged, reference only)
  - src-tauri/crates/gamelib-engine/tests/crossover_launch_shape.rs (the RF1 desk tests; the RED/GREEN cases for this fix were added here in 9f3c298b6)
  - src/backend/storeManagers/steam/bridge/overlay/launchOverlay.ts (the Steam twin, fixed in 7806116fd: probeStartedStockServer)
severity: medium
platform: macos
ready: code
found_by: 'debug session steam-fallback-engine-relaunch (2026-12-06): the Steam bridge fix left this twin on purpose (Rust, other path).'
---

## Resolution (2026-12-06)

Debug session `rust-nonsteam-fallback-relaunch` (`.planning/debug/resolved/rust-nonsteam-fallback-relaunch.md`), fix commit
`9f3c298b6`. Both Open questions are answered below; the suspicion held.

- The fallback launch's wine prefix IS the bottle the probe names: `build_fallback_game_settings` sets
  `winePrefix = bottle_dir(ctx, bottle_name)` for the same `bottle_name` the decision hands the probe as `CX_BOTTLE`. A new
  test pins it (`a_fallback_launch_runs_in_the_bottle_the_probe_named`). The probe also runs for every Automatic or
  CrossOver title on every launch; only a `pinned:` or `wine-manager:` override returns before it.
- The fix is `probe_left_server_for_fallback` in `gamelib-engine/src/launch/step.rs`: true for a built-in selection over a
  pre-flight that found CrossOver (Healthy, Expired or Broken, i.e. the probe ran), OR-ed with `prepare_left_server_warm`
  at the one call site, so the existing `kill_bottle_wineserver` call covers it (still skipped while a game runs in the
  bottle). Unlike the sketch above it does not use `!switched` or a `Prepared` outcome: the switch's DXVK-retry path answers
  `switched` without any kill, and a DXVK failure on the built-in engine still launches. An override (no pre-flight) and
  `cx-missing` stop nothing. No new spawn, task or exit work.
- Seven new cases in `crossover_launch_shape.rs` plus a truth table in `step.rs`: RED at HEAD (3 of 17: Expired with the
  marker already pinned, cx-broken, and a switch that answers `switched` and kills nothing), GREEN with the fix; the full
  `cargo test -p gamelib-engine`, `cargo fmt --check` and `cargo clippy --all-targets` pass.
- NOT live-verified: an automatic fallback needs CrossOver expired or broken, which cannot be arranged without damaging the
  setup. The claim that a Staging client dies against the probe's server rests on the Steam-side hand experiment (same
  binaries and prefix layout; not repeated on a legendary/nile/GOG bottle), the code reading and these tests. A
  `pnpm tauri:dev` restart picks the Rust change up (gamelib-engine is compiled into the shell); no sidecar rebuild is
  needed.

## Problem

Debug session `steam-fallback-engine-relaunch` (fix `7806116fd`) found, for the Steam bridge, that an AUTOMATIC fallback to
the built-in engine (the pre-flight said `cx-expired`, `cx-broken` or `cx-inconclusive`) re-runs the stock
`wine --demo-status` probe on every launch. The probe boots the bottle's CrossOver wineserver, which lingers about 3.2 s
after the probe wrapper exits (about 1.2 s past the point GameLib's runner returns). A pinned Wine-Staging client that
meets that server in the same prefix exits 1 within 0.05 s with `wine client error:0: version mismatch 1809/965`
(CrossOver server protocol 965 against Staging 1809). Reproduced by hand with the real CrossOver 26.3 probe and the pinned
Staging 11.20 client on an APFS clone of a real bottle; with the stock `wineserver -k` between them the client runs.

Launch 1 of a fallback is protected because the engine switch (marker `crossover` -> `pinned`) runs `kill_previous`. Every
later launch has the marker already on the pin, so the switch returns `prepared(false)` and kills nothing.

The Rust non-Steam path has the same shape and was not touched. `prepare_left_server_warm` (`launch/step.rs`) is

```rust
probe_healthy
    && !prepared.switched
    && matches!(prepared.outcome, PrepareOutcome::Prepared)
    && matches!(selection, EngineSelection::Crossover { .. })
```

so the RF1 `kill_bottle_wineserver` runs only for a healthy CrossOver selection. A legendary, nile or GOG title whose
selection is an automatic fallback (`Pinned` or Wine Manager, preflight `Expired` / `Broken` / `Inconclusive`) relaunched
in the same boot gets no stop, and its Staging wine child can meet the probe's CrossOver server.

Different mechanism from RF1's own: RF1 is a sync-env mismatch on a CrossOver client; this is a wine protocol-version
refusal by a Staging client. Same remedy.

## Fix

Stop the probe's stock CrossOver server after the probe whenever the probe ran on this launch and the selection is not
CrossOver, mirroring `probeStartedStockServer` in `launchOverlay.ts`: true for a built-in engine chosen from the probe's
verdict, false for an engine override (`decide_launch_engine` returns before any probe for `pinned:` and `wine-manager:`
overrides) and for `cx-missing` (no CrossOver to ask). Use the same `kill_bottle_wineserver` call with the stock bin dir.
Do not stop for an override: it would add a CrossOver lookup per launch for nothing.

Add the RED case to `crossover_launch_shape.rs` first (fallback selection with `Expired`, marker already pinned, expects the
stock kill; override and `cx-missing` expect none).

## Open

- Confirm for the non-Steam path that the fallback launch's wine prefix is the same bottle the probe names (`CX_BOTTLE`).
  For the Steam bridge it is (`getBridgeBottleSettings` points the fallback at the CrossOver bottle directory); for a
  legendary/nile/GOG title the bottle comes from the title's own settings, so check it in the RED test setup rather than
  assume it.
- No live arm: an automatic fallback needs CrossOver expired or broken, which cannot be arranged without damaging the
  setup. As on the Steam side, expect unit-level and real-binary hand-experiment evidence only (spike 060's sandbox shows
  the expired probe also leaves the server up).
