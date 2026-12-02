/**
 * The Steam boot-probe oracle (Phase 90, D-14): the the boot credential probe (90-01) golden family.
 *
 * RETIRED (90-17): `SteamUser.probeCredentialPresence` is deleted, so the TypeScript run of every case is retired through `retiredCases`
 * (there is no TypeScript left to drive). The 9 committed goldens and the MANIFEST stay: the Rust replay in
 * `src-tauri/crates/gamelib-steamsvc/tests` keeps checking the port against them, and this test keeps the manifest, the
 * floor and the folder in step with the case list. The case table and the runner that produced the goldens are not
 * kept: to re-record, restore this file from the commit before 90-17.
 */
import {
  assertManifest,
  expectEmptyCasesToFail,
  retiredCases,
  steamSvcGoldenMode,
  syncManifest
} from 'backend/testUtils/steamServicesOracle/harness'

const FAMILY = 'probe'
const MODE = steamSvcGoldenMode()

/**
 * The floor the test itself carries (82 D-05): lowering `MANIFEST.json` alone cannot weaken it. The recorded count is
 * the floor.
 */
export const PROBE_FLOOR = 9

/** Every case id the family recorded. Each one is retired. */
const CASE_IDS: readonly string[] = [
  'probe--signed-in-absent-is-expired',
  'probe--signed-in-present-is-healthy',
  'probe--signed-in-second-probe-inside-failure-memo',
  'probe--signed-in-second-probe-served-from-cache',
  'probe--signed-in-thrown-read-is-unknown',
  'probe--signed-in-unreadable-timeout-is-unknown',
  'probe--signed-in-unreadable-unavailable-is-unknown',
  'probe--signed-out-flag-absent',
  'probe--signed-out-flag-false'
]

describe('steam services oracle: probe', () => {
  const retired = retiredCases(FAMILY, CASE_IDS, MODE)

  it('retires every case: its golden stays committed for the Rust replay', () => {
    expect(retired.size).toBe(CASE_IDS.length)
    expect(retired.size).toBeGreaterThanOrEqual(PROBE_FLOOR)
  })

  it('keeps the manifest, the floor and the folder in step with the case list', () => {
    syncManifest(FAMILY, CASE_IDS, PROBE_FLOOR, MODE)
    assertManifest(FAMILY, CASE_IDS, PROBE_FLOOR, MODE)
  })

  it('fails the floor guard on an empty case list', () => {
    expectEmptyCasesToFail(FAMILY, PROBE_FLOOR)
  })
})
