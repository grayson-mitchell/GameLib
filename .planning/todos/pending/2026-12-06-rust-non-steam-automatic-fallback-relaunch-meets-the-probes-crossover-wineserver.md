---
created: 2026-12-06T17:00:00.000Z
title: "A legendary/nile/GOG relaunch on an automatic fallback engine can meet the pre-flight probe's CrossOver wineserver: the Rust RF1 stop covers only a healthy CrossOver selection"
area: launch
files:
  - src-tauri/crates/gamelib-engine/src/launch/step.rs (prepare_left_server_warm ~L491; its one call site ~L820 gates the RF1 kill_bottle_wineserver)
  - src-tauri/crates/gamelib-engine/src/bottles/switch.rs (prepare_body: a same-engine launch returns prepared(false) at ~L566-578 with no kill; kill_previous ~L302 runs only on a real change)
  - src-tauri/crates/gamelib-engine/tests/crossover_launch_shape.rs (the RF1 desk tests; the natural home for a RED case)
  - src/backend/storeManagers/steam/bridge/overlay/launchOverlay.ts (the Steam twin, fixed in 7806116fd: probeStartedStockServer)
severity: medium
platform: macos
ready: code
found_by: 'debug session steam-fallback-engine-relaunch (2026-12-06): the Steam bridge fix left this twin on purpose (Rust, other path).'
---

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
