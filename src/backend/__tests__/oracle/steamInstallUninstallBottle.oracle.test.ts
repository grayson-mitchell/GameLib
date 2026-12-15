/**
 * The bottled Steam uninstall oracle (Phase 96.3-10): the `uninstall_bottle` golden family, recorded from the real
 * `uninstallBottleGameDirectly` and `requestBottleSetupForUninstall` (`uninstallBottle.ts`) over a recorded
 * `SteamGameHandle` whose library entry sat in the profile's `GameLibSteam` bottle, on a fake HOME that held the
 * bottle's own files (record before port, 95.3 Pitfall 1). Every Rust call the TypeScript made across the boundary was a
 * scripted reply of the case, so each golden carries the seed, the ordered calls with their replies, the answer, the
 * frames and notices sent, and the files created and removed.
 *
 * RETIRED (96.3-17): `uninstallBottle.ts` is deleted. The bottled uninstall is Rust's (`uninstall_bottle_directly` in
 * `gamelib-steaminstall/src/bottle_delete.rs`, 96.3-11) and `failUninstall`, the one notice the bridge uninstall still
 * sends, lives in `bridgeMaintenanceDriver.ts`, so there is no TypeScript left to drive and every case is retired
 * through `retiredCases` (the 90.1-24 precedent, as in `steamInstallUninstall.oracle.test.ts`). The 14 committed goldens
 * and the MANIFEST stay: `gamelib-steaminstall/tests/golden_uninstall_bottle.rs` replays them against the Rust op, and
 * this test keeps the manifest, the floor and the folder in step with the case list. The case table and the runner that
 * produced the goldens are not kept: to re-record, restore this file from the commit before 96.3-17.
 */
import {
  assertManifest,
  expectEmptyCasesToFail,
  retiredCases,
  steamInstallGoldenMode,
  syncManifest
} from 'backend/testUtils/steamInstallOracle/harness'

const FAMILY = 'uninstall_bottle'
const MODE = steamInstallGoldenMode()

/** The floor the test itself carries (82 D-05); the recorded count is the floor. */
const UNINSTALL_BOTTLE_FLOOR = 14

const ID = (name: string): string => `uninstall_bottle--${name}`

/** Every case id the family recorded. Each one is retired. */
const CASE_IDS: readonly string[] = [
  ID('acf-path-outside-common-refused'),
  ID('bottle-uninstall-removes'),
  ID('copy-already-absent'),
  ID('entry-not-in-bottle-refused'),
  ID('guard-refuses-with-notice'),
  ID('manifest-downloading-refused'),
  ID('manifest-remove-fails'),
  ID('manifest-unreadable-refused'),
  ID('nested-installdir-refused'),
  ID('non-numeric-appid-refused'),
  ID('observe-rejects'),
  ID('removal-fails-after-start'),
  ID('shared-installdir-manifest-only'),
  ID('unprovisioned-requests-setup')
]

describe(`steam install oracle: ${FAMILY}`, () => {
  const retired = retiredCases(FAMILY, CASE_IDS, MODE)

  it('retires every case: its golden stays committed for the Rust replay', () => {
    expect(retired.size).toBe(CASE_IDS.length)
    expect(retired.size).toBeGreaterThanOrEqual(UNINSTALL_BOTTLE_FLOOR)
  })

  it('keeps the manifest, the floor and the folder in step with the case list', () => {
    syncManifest(FAMILY, CASE_IDS, UNINSTALL_BOTTLE_FLOOR, MODE)
    assertManifest(FAMILY, CASE_IDS, UNINSTALL_BOTTLE_FLOOR, MODE)
  })

  it('fails the floor guard on an empty case list', () => {
    expectEmptyCasesToFail(FAMILY, UNINSTALL_BOTTLE_FLOOR)
  })
})
