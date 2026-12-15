# Deferred items: phase 95.3

## Found by 95.3-19 (out of its scope)

- **RESOLVED in 95.3-20 (2026-12-10):** `steamUpdateState` lost its `export` keyword (the declaration stays);
  `pnpm find-deadcode` exits 0. Original finding: `pnpm find-deadcode` fails with `new knip finding: exports | src/common/types/ipc/sidecarInternal.ts | steamUpdateState`.
  `steamUpdateState` is now used only inside `sidecarInternal.ts` (lines 154 and 224); its last outside importer went with
  `steamlibUpdateInvalidate` in 95.3-18 (`5a036f8da`). Fix: drop the `export` keyword (or tag it `@public` if a later plan
  imports it). Not caused by 95.3-19; the three files it deleted or edited do not touch `sidecarInternal.ts`.
  The three `Maintenance*` findings 95.3-14 recorded (`MaintenanceHandle`, `MaintenanceInFlight`, `MaintenanceSeedOptions`)
  are gone: `maintenanceRig.ts` was deleted here.
