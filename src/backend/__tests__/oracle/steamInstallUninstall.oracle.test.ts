/**
 * The Steam native-uninstall oracle (Phase 90.1, D-14): the golden/uninstall family, recorded from the
 * TypeScript before the Rust `uninstall.rs` / `delete.rs` port (90.1-13).
 *
 * golden/uninstall recorded the real `uninstall()` (`gameUninstall.ts`) on a real `SteamGame` whose install sat in the
 * profile's one native Steam library, native-root half only (user ruling 1: the bridge, bottle and adoption-dependent
 * halves stay TS in the route shell). `input = { appId, mode }`, the shape `steaminstall_uninstall_native` takes:
 * `gamelib` (the "Delete Steam games directly in GameLib" setting ON), `direct` (the guarded removal of an install the
 * running Steam never adopted) and `delegate` (`steam://uninstall/<id>` and the uninstall poll start). The uninstall
 * terminals are tagged `refresh-during-install` (D-12 item 1's uninstall); the removed-outside and refusal cases
 * `crash-boot-reconcile` (item 3).
 *
 * RETIRED (90.1-24): `gameUninstall.ts`, `nativeDelete.ts` and `removeAllCopies.ts` are deleted (D-08). The routing and
 * the pending-adoption read stay TS in `uninstallRouteShell.ts` (`uninstallRouteShell.test.ts`), and every native
 * terminal is Rust's, so there is no TS left to drive and every case is retired through `retiredCases`. The 28
 * committed goldens and the MANIFEST stay: `gamelib-steaminstall/tests/golden_uninstall.rs` replays them against the
 * Rust op, and this test keeps the manifest, the floor and the folder in step with the case list. The case table and
 * the runner that produced the goldens are not kept: to re-record, restore this file from the commit before 90.1-24.
 */
import {
  assertManifest,
  expectEmptyCasesToFail,
  retiredCases,
  steamInstallGoldenMode,
  syncManifest
} from 'backend/testUtils/steamInstallOracle/harness'

const FAMILY = 'uninstall'
const MODE = steamInstallGoldenMode()

/** The floor the test itself carries (82 D-05); the recorded count is the floor. */
const UNINSTALL_FLOOR = 28

/** Every case id the family recorded. Each one is retired. */
const CASE_IDS: readonly string[] = [
  'uninstall--delegate-poll-start-rejected',
  'uninstall--delegate-steam-uninstall',
  'uninstall--direct-ok',
  'uninstall--direct-refused-protected-root',
  'uninstall--gamelib-delete-ok',
  'uninstall--gamelib-error-18-not-installed-deletes',
  'uninstall--gamelib-error-18-signed-out-deletes',
  'uninstall--gamelib-helper-missing-deletes',
  'uninstall--gamelib-observe-rejected-fails',
  'uninstall--gamelib-refused-inside-known-install',
  'uninstall--gamelib-refused-install-in-progress',
  'uninstall--gamelib-refused-nested-installdir',
  'uninstall--gamelib-refused-outside-trust-root',
  'uninstall--gamelib-refused-process-in-folder',
  'uninstall--gamelib-refused-protected-root',
  'uninstall--gamelib-refused-ps-failed',
  'uninstall--gamelib-refused-running-app-id',
  'uninstall--gamelib-refused-running-check-failed',
  'uninstall--gamelib-refused-safety-unreachable',
  'uninstall--gamelib-refused-steam-error-16-running',
  'uninstall--gamelib-refused-symlinked-root',
  'uninstall--gamelib-remove-failed-part-way',
  'uninstall--gamelib-removed-outside',
  'uninstall--gamelib-steam-error-2-kept',
  'uninstall--gamelib-steam-uninstalled',
  'uninstall--refused-invalid-app-id',
  'uninstall--refused-root-null-no-install-path',
  'uninstall--refused-root-null-outside-libraries'
]

describe(`steam install oracle: ${FAMILY}`, () => {
  const retired = retiredCases(FAMILY, CASE_IDS, MODE)

  it('retires every case: its golden stays committed for the Rust replay', () => {
    expect(retired.size).toBe(CASE_IDS.length)
    expect(retired.size).toBeGreaterThanOrEqual(UNINSTALL_FLOOR)
  })

  it('keeps the manifest, the floor and the folder in step with the case list', () => {
    syncManifest(FAMILY, CASE_IDS, UNINSTALL_FLOOR, MODE)
    assertManifest(FAMILY, CASE_IDS, UNINSTALL_FLOOR, MODE)
  })

  it('fails the floor guard on an empty case list', () => {
    expectEmptyCasesToFail(FAMILY, UNINSTALL_FLOOR)
  })
})
