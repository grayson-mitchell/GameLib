/**
 * The Steam native-update oracle (Phase 90.1, D-14): the golden/update_native family.
 *
 * golden/update_native recorded the real `updateRegisteredSteamGame` (`updateNative.ts`) on a real `SteamGame` for a
 * Steam-registered install: the running-game check, the ACF read, the owner's known state, the InstallApp helper run
 * or the `steam://nav/games/details/<id>` hand-off, the update-aware poll start (with its `awaitingUpdate` and
 * `installAppRetry` options) and the owner invalidate on an already-current game. `input = { appId,
 * experimentalInstallApp }`; every case is tagged `update-badge` (D-12 item 2).
 *
 * RETIRED (90.1-22): `updateNative.ts` is deleted (D-08). `SteamGame.update()` sends `steaminstall_update_native` with
 * the setting it reads (`updateDispatch.test.ts`), and the hand-off is Rust's (`update_native.rs`). There is no TS left
 * to drive, so every case is retired through `retiredCases`. The 15 committed goldens and the MANIFEST stay:
 * `gamelib-steaminstall/tests/golden_update_native.rs` replays them against the Rust op, and this test keeps the
 * manifest, the floor and the folder in step with the case list. The case table and the runner that produced the
 * goldens are not kept: to re-record, restore this file from the commit before 90.1-22.
 */
import {
  assertManifest,
  expectEmptyCasesToFail,
  retiredCases,
  steamInstallGoldenMode,
  syncManifest
} from 'backend/testUtils/steamInstallOracle/harness'

const FAMILY = 'update_native'
const MODE = steamInstallGoldenMode()

/** The floor the test itself carries (82 D-05); the recorded count is the floor. */
const UPDATE_NATIVE_FLOOR = 15

/** Every case id the family recorded. Each one is retired. */
const CASE_IDS: readonly string[] = [
  'update_native--acf-pending-target-equal-build-uses-pics',
  'update_native--acf-pending-target-zero-no-target',
  'update_native--acf-pending-target',
  'update_native--already-current-invalidates',
  'update_native--handoff-poll-not-owned',
  'update_native--handoff-poll-start-rejected',
  'update_native--installapp-error',
  'update_native--installapp-helper-missing-retry',
  'update_native--installapp-ok',
  'update_native--installapp-unavailable-retry',
  'update_native--invalid-app-id',
  'update_native--no-acf-hands-off',
  'update_native--other-game-running-hands-off',
  'update_native--pics-newer-steam-details-handoff',
  'update_native--running-refusal'
]

describe(`steam install oracle: ${FAMILY}`, () => {
  const retired = retiredCases(FAMILY, CASE_IDS, MODE)

  it('retires every case: its golden stays committed for the Rust replay', () => {
    expect(retired.size).toBe(CASE_IDS.length)
    expect(retired.size).toBeGreaterThanOrEqual(UPDATE_NATIVE_FLOOR)
  })

  it('keeps the manifest, the floor and the folder in step with the case list', () => {
    syncManifest(FAMILY, CASE_IDS, UPDATE_NATIVE_FLOOR, MODE)
    assertManifest(FAMILY, CASE_IDS, UPDATE_NATIVE_FLOOR, MODE)
  })

  it('fails the floor guard on an empty case list', () => {
    expectEmptyCasesToFail(FAMILY, UPDATE_NATIVE_FLOOR)
  })
})
