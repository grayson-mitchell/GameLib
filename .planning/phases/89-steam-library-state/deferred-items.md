# Phase 89 deferred items

## From 89-03 (out of scope, not caused by that plan)

- `src/backend/testUtils/shortcutsIconGeometry/__tests__/iconGeometry.oracle.test.ts` fails on a darwin checkout with
  `icon_geometry: MANIFEST.json is missing` (raised from `iconGeometryGoldens.ts:182`). The golden manifest is not tracked in
  this working tree. Found while running `pnpm exec jest src/backend/testUtils` as a wider check; it is unrelated to the Steam
  library seam and was not touched.
