/**
 * The Steam bridge install-tree walk oracle (Phase 95-05, D-14): the golden/walk family the Rust
 * `gamelib-steambridge` scan placement is held to.
 *
 * RETIRED (97.3-16): `findRuntimeLoadedSteamApiDlls`, `findUnrealLayout` and `resolveWalkRoot` are deleted from
 * `bridgeScan.ts` (their last callers went with the TS DRM mode in 97.3-14), so there is no TS left to drive and every
 * case is retired through `retiredCases`. The committed goldens and the MANIFEST stay: `gamelib-steambridge`'s
 * `golden_walk` replays them against the Rust walk, and this test keeps the manifest, the floor and the folder in
 * step with the case list. `isContainedWithin`, the one export left, is unit-tested in `bridgeScan.test.ts`. The case
 * table and the runner that produced the goldens are not kept: to re-record, restore this file from the commit before
 * 97.3-16.
 */
import {
  assertManifest,
  expectEmptyCasesToFail,
  retiredCases,
  steamBridgeGoldenMode,
  syncManifest
} from 'backend/testUtils/steamBridgeOracle/harness'

const FAMILY = 'walk'
const MODE = steamBridgeGoldenMode()

/** The floor the test itself carries (82 D-05); the recorded count is the floor. */
const WALK_FLOOR = 36

/** Every case id the walk family recorded. Each one is retired. */
const CASE_IDS: readonly string[] = [
  'walk--contain-dotdot',
  'walk--contain-inside',
  'walk--contain-sibling-prefix',
  'walk--contain-symlink-out',
  'walk--importer-512-file-cap',
  'walk--importer-engine-dll-imports-steam-api',
  'walk--importer-priority-paths-first',
  'walk--importer-scan-errors-and-none-skipped',
  'walk--importer-symlinks-skipped',
  'walk--managed-256-assembly-cap',
  'walk--managed-dir-is-a-symlink',
  'walk--managed-effective-arch',
  'walk--managed-il2cpp-not-scanned',
  'walk--managed-mono-x64',
  'walk--managed-mono-x86',
  'walk--managed-none',
  'walk--managed-partition-vectors',
  'walk--managed-symlinked-and-junk-assemblies',
  'walk--root-install-root-inside',
  'walk--root-install-root-outside',
  'walk--root-no-install-root',
  'walk--runtime-depth-5-not-found',
  'walk--runtime-exact-name-rule',
  'walk--runtime-extra-roots-deduped',
  'walk--runtime-found-at-depth-0-1-and-4',
  'walk--runtime-missing-root',
  'walk--runtime-orig-backup-never-a-candidate',
  'walk--runtime-shim-flagged',
  'walk--runtime-symlinks-skipped',
  'walk--unreal-engine-folder-is-a-symlink',
  'walk--unreal-engine-without-steamworks',
  'walk--unreal-no-engine-folder',
  'walk--unreal-root-outside-the-bottle',
  'walk--unreal-shipping-and-steamworks',
  'walk--unreal-shipping-exes-capped-at-eight',
  'walk--unreal-steamworks-and-shipping-symlinks'
]

describe('steam bridge oracle: walk', () => {
  const retired = retiredCases(FAMILY, CASE_IDS, MODE)

  it('retires every case: its golden stays committed for the Rust replay', () => {
    expect(retired.size).toBe(CASE_IDS.length)
    expect(retired.size).toBeGreaterThanOrEqual(WALK_FLOOR)
  })

  it('keeps the manifest, the floor and the folder in step with the case list', () => {
    syncManifest(FAMILY, CASE_IDS, WALK_FLOOR, MODE)
    assertManifest(FAMILY, CASE_IDS, WALK_FLOOR, MODE)
  })

  it('fails the floor guard on an empty case list', () => {
    expectEmptyCasesToFail(FAMILY, WALK_FLOOR)
  })
})
