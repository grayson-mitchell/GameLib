---
created: 2026-12-13T01:30:00.000Z
title: "direct_bridge_verdict's recorded ceg PE is appended ASCII, not a CEG resource"
area: steam
files:
  - src/backend/__tests__/oracle/steamBridgeDirectVerdict.oracle.test.ts (buildExe 'ceg')
  - src/backend/storeManagers/steam/bridge/__tests__/fixtures/importPe.ts (trailingAscii)
  - src-tauri/crates/gamelib-steambridge/tests/fixtures/golden/direct_bridge_verdict/direct_bridge_verdict--ceg-markers-steam-drm.json
  - src-tauri/crates/gamelib-steamlaunch/tests/golden_direct_bridge_verdict.rs (CEG_FIXTURE)
severity: minor
platform: any
ready: code
---

## Problem

The `ceg-markers-steam-drm` case of the `direct_bridge_verdict` family (97-02) is a PE with `STEAM_SPLIT_GUID`
appended after its content as plain ASCII (`buildImportPe({ trailingAscii })`). The shared scan stub answered "CEG
markers" by finding those bytes. Real CEG is an `RT_RCDATA` resource whose NAME is the marker, which the Rust
`scan_steam_drm` reads (a port of `peSteamDrm.ts`), so the real Rust scan answers a clean PE for this fixture and
`golden_direct_bridge_verdict.rs` names the case as a finding (97-06, 97-02 D5) rather than patching it. The Rust
scanner is right; the fixture is not a CEG PE. The replay is proven against a real CEG resource in
`the_real_pe_drm_probe_reads_a_real_ceg_resource`.

## Fix

Build the `ceg` exe with a real resource directory (the tree that test writes into the import PE's section), re-record
the case from the TypeScript, and drop `CEG_FIXTURE` from the replay so the real-probe tests expect no finding.

## Resolution (2026-12-24)

Fixed in `c40e85d2e3` (quick 261224-fjd). The case's exe is now the clean case's exe with a real `RT_RCDATA` resource named by the
marker, and `CEG_FIXTURE` is gone, so the real-probe tests expect no finding. The exe was rebuilt by a Rust builder instead of being
re-recorded from the TypeScript; the recorded answers are unchanged and the real scan agrees with them.
