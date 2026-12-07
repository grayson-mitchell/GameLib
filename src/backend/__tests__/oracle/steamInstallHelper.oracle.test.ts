/**
 * The Steam bridge-helper request oracle (Phase 90.1, D-14, T-79-104, T-80-38): the golden/helper
 * family, recorded from the TypeScript before the Rust `helper.rs` port (90.1-11, 90.1-13).
 *
 * Each case calls one request of `steamInstallApp.ts` (`requestSteamInstallApp`,
 * `requestSteamUninstallApp`, `requestSteamValidateApp`, `requestSteamMoveApp`) through the real run
 * seam `createSteamInstallAppRun`, over a scripted `ProcessRunner`. Nothing is ever run: the runner
 * records `{ argv, timeoutMs }` (argv[0] is the helper path) as the step's `spawns` and answers the
 * case's scripted `RunResult`. The step `result` is:
 *  - `outcome`: what the request answered;
 *  - `run`: the runner options the seam passed for each spawn (`timeoutMs`, the 64 KiB
 *    `maxBufferBytes` stdout cap, `windowsHide`, `stdin`, and whether an abort `signal` rode along);
 *  - `logs`: the `backend/logger` warnings the request wrote (the stderr tail included).
 *
 * The refusals before any spawn are pinned with `spawns: []`: a non-numeric or over-long appId, a
 * missing helper, a non-macOS host for uninstall/validate/move, and (op `moveRegisteredSteamGame`,
 * `moveNative.ts`, where the check lives) a picked folder over `STEAM_LIBRARY_PATH_MAX_BYTES`.
 * The host is passed explicitly (`platform`), so the goldens do not depend on the machine.
 *
 * Each case runs in a fresh fake HOME (D-20) with the helper seeded as a file there.
 *
 * RETIRED (90.1-26): `steamInstallApp.ts` is deleted (D-08; the helper requests ride the steaminstall shims since
 * 90.1-25, and `createSteamInstallAppRun` lives in `bridge/otherSessionPlaying.ts`), and `moveNative.ts` moves through
 * its shim, so there is no TS left to drive and every case is retired through `retiredCases`. The committed goldens
 * and the MANIFEST stay: `gamelib-steaminstall/tests/golden_helper.rs` replays them against the Rust helper port, and
 * this test keeps the manifest, the floor and the folder in step with the case list. The case table and the runner
 * that produced the goldens are not kept: to re-record, restore this file from the commit before 90.1-26.
 */
import {
  assertManifest,
  expectEmptyCasesToFail,
  retiredCases,
  steamInstallGoldenMode,
  syncManifest
} from 'backend/testUtils/steamInstallOracle/harness'

const MODE = steamInstallGoldenMode()

/** The floor the test itself carries (82 D-05); the recorded count is the floor. */
const HELPER_FLOOR = 32

/** Every case id the helper family recorded. Each one is retired. */
const HELPER_CASE_IDS: readonly string[] = [
  'helper--install-appid-too-long',
  'helper--install-error',
  'helper--install-helper-missing',
  'helper--install-noise-after-result',
  'helper--install-non-numeric-appid',
  'helper--install-non-object-result-line',
  'helper--install-ok',
  'helper--install-ok-library-path',
  'helper--install-ok-without-folder-index',
  'helper--install-oversize-stdout',
  'helper--install-spawn-throws',
  'helper--install-timeout-no-output',
  'helper--install-timeout-with-result-line',
  'helper--install-trailing-noise',
  'helper--install-unavailable',
  'helper--install-unrecognised-result',
  'helper--move-error-stage',
  'helper--move-non-numeric-appid',
  'helper--move-not-settled',
  'helper--move-path-too-long-refused-before-spawn',
  'helper--move-refused',
  'helper--move-wait-ok-add-library',
  'helper--uninstall-error-installed-apps',
  'helper--uninstall-error-installed-apps-negative',
  'helper--uninstall-non-numeric-appid',
  'helper--uninstall-ok',
  'helper--uninstall-unavailable',
  'helper--uninstall-unsupported-platform',
  'helper--validate-no-wait-ok',
  'helper--validate-refused',
  'helper--validate-unavailable',
  'helper--validate-wait-ok'
]

describe(`steam install oracle: helper`, () => {
  const retired = retiredCases('helper', HELPER_CASE_IDS, MODE)

  it('retires every case: its golden stays committed for the Rust replay', () => {
    expect(retired.size).toBe(HELPER_CASE_IDS.length)
    expect(retired.size).toBeGreaterThanOrEqual(HELPER_FLOOR)
  })

  it('keeps the manifest, the floor and the folder in step with the case list', () => {
    syncManifest('helper', HELPER_CASE_IDS, HELPER_FLOOR, MODE)
    assertManifest('helper', HELPER_CASE_IDS, HELPER_FLOOR, MODE)
  })

  it('fails the floor guard on an empty case list', () => {
    expectEmptyCasesToFail('helper', HELPER_FLOOR)
  })
})
