---
created: 2026-12-14T12:00:00.000Z
title: "The drivers' drmWineserverBinDir reads the TS DRM runner registry, which nothing fills after the 97.3 cutover"
area: steam
files:
  - src/backend/storeManagers/steam/bridgeInstallDriver.ts:474-480 (drmWineserverBinDir)
  - src/backend/storeManagers/steam/bridgeBottleLifecycle.ts:174 (bridgeBottleFacts drmRunnerBinDir)
  - src/backend/storeManagers/steam/bridgeMaintenanceDriver.ts:176 (redistArgs)
  - src-tauri/crates/gamelib-steambridge/src/head/prod.rs:842 (drm_runner_bin_dir from the Rust registry)
severity: medium
platform: any
ready: code
---

## Problem

Research assumption A5 (97.1), carried forward by 97.1-12. Today the DRM mode's launch setup registers its compatibility
runner in the TypeScript `createDrmBridgeRunners` registry (`steamLaunchRuntime.drmRunners`). Two 98 readers of that
registry hand a DRM runner's bin dir to Rust so the redist pass can end that runner's wineserver:

- `drmWineserverBinDir` (`bridgeInstallDriver.ts:474-480`), which the install driver sends as `wineserverBinDir` and the
  maintenance driver's `redistArgs` (`bridgeMaintenanceDriver.ts:176`) reuses;
- `bridgeBottleFacts` (`bridgeBottleLifecycle.ts:174`), which fills `drmRunnerBinDir` of the launch facts.

After the 97.3 cutover Play runs through the Rust head, which registers DRM runners in its own `RunnerRegistry`
(`head/prod.rs:842` already fills `drm_runner_bin_dir` from it for the launch facts). Nothing fills the TS registry any
more, so `drmWineserverBinDir` answers `undefined` for a DRM title, `wineserverBinDir` is never sent, and the redist pass
stops ending a DRM runner's wineserver (threat T-97.1-47). An install, update or verify then runs its shared redists
beside a wineserver it should have stopped.

## Fix

Before or with the 97.3 cutover, either make the drivers ask Rust for the bin dir (an op or a field of an existing op's
facts over the `RunnerRegistry`), or fold the redist facts into Rust so TS stops sending them. Delete the TS
`drmRunners` readers once nothing reads them. Prove it with a DRM title's redist pass after an install or update: the
runner's wineserver ends before the redists run.

## Resolution (97.3-11, 2026-12-15)

Completed by folding the redist facts into Rust: the redist, install, update and verify ops read a registered runner from
the head's own `RunnerRegistry` (`head::runner_for`), stop that runner's wineserver first and run under the runner's
bottle settings (a runner wins); the bottle stop ops compute their facts from Rust state (`head::bottle_facts`). The
wire members `wineserverBinDir` and the stop family's `facts` are gone, and the TS readers `drmWineserverBinDir`,
`bridgeBottleFacts` and the maintenance driver's reader are deleted. Proved by the ordering and settings tests in
`redist/mod.rs` and `tests/head_prod_smoke.rs`, not by a live DRM title (none outdated here).
