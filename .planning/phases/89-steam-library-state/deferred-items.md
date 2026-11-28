# Phase 89 deferred items

## From 89-03 (out of scope, not caused by that plan)

- `src/backend/testUtils/shortcutsIconGeometry/__tests__/iconGeometry.oracle.test.ts` fails on a darwin checkout with
  `icon_geometry: MANIFEST.json is missing` (raised from `iconGeometryGoldens.ts:182`). The golden manifest is not tracked in
  this working tree. Found while running `pnpm exec jest src/backend/testUtils` as a wider check; it is unrelated to the Steam
  library seam and was not touched.

## From 89-06 (out of scope, not caused by that plan)

- `src/backend/__tests__/humbleFixtureRedaction.test.ts` fails two tests ("no committed Humble fixture carries a secret or an
  identity" and the `recorded/real` operator-account capture) over the untracked
  `src-tauri/crates/gamelib-humble/tests/fixtures/recorded/real/` directory that was already in the working tree when 89-06
  started. Found while running `npx jest src/backend/__tests__` as a wider check; it is a Humble (Phase 94) matter and was not
  touched. The `iconGeometry.oracle.test.ts` failure noted above is also still present.
