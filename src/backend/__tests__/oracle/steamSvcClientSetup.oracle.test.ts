/**
 * The Steam client-setup oracle (Phase 90, D-14): the the Steam client setup (90-06) golden family.
 *
 * RETIRED (90-17): `clientSetup.ts` is deleted, so the TypeScript run of every case is retired through `retiredCases`
 * (there is no TypeScript left to drive). The 23 committed goldens and the MANIFEST stay: the Rust replay in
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

const FAMILY = 'client_setup'
const MODE = steamSvcGoldenMode()

/**
 * The floor the test itself carries (82 D-05): lowering `MANIFEST.json` alone cannot weaken it. The recorded count is
 * the floor.
 */
export const CLIENT_SETUP_FLOOR = 23

/** Every case id the family recorded. Each one is retired. */
const CASE_IDS: readonly string[] = [
  'client_setup--blank-steam-path-win32',
  'client_setup--guided-darwin',
  'client_setup--guided-darwin-already-downloaded',
  'client_setup--guided-darwin-download-fails',
  'client_setup--guided-darwin-spawn-fails',
  'client_setup--guided-download-fails',
  'client_setup--guided-linux-link-out',
  'client_setup--guided-linux-link-out-fails',
  'client_setup--guided-spawn-fails',
  'client_setup--guided-win32',
  'client_setup--guided-win32-already-downloaded',
  'client_setup--guided-win32-progress-clamped',
  'client_setup--guided-win32-spawn-throws',
  'client_setup--needs-install-darwin',
  'client_setup--needs-install-linux',
  'client_setup--needs-install-win32',
  'client_setup--needs-launch-darwin',
  'client_setup--needs-launch-linux',
  'client_setup--needs-launch-win32',
  'client_setup--non-numeric-appid',
  'client_setup--ready-darwin',
  'client_setup--ready-linux',
  'client_setup--ready-win32'
]

describe('steam services oracle: client_setup', () => {
  const retired = retiredCases(FAMILY, CASE_IDS, MODE)

  it('retires every case: its golden stays committed for the Rust replay', () => {
    expect(retired.size).toBe(CASE_IDS.length)
    expect(retired.size).toBeGreaterThanOrEqual(CLIENT_SETUP_FLOOR)
  })

  it('keeps the manifest, the floor and the folder in step with the case list', () => {
    syncManifest(FAMILY, CASE_IDS, CLIENT_SETUP_FLOOR, MODE)
    assertManifest(FAMILY, CASE_IDS, CLIENT_SETUP_FLOOR, MODE)
  })

  it('fails the floor guard on an empty case list', () => {
    expectEmptyCasesToFail(FAMILY, CLIENT_SETUP_FLOOR)
  })
})
