/**
 * The Steam Verify oracle (Phase 90.1, D-14): the golden/validate family, recorded from the TypeScript
 * before the Rust `validate.rs` port (90.1-13).
 *
 * Drives the real `validateRegisteredSteamGame` (`validateNative.ts`) on a real `SteamGame` for a
 * Steam-registered install over a fake HOME, through its real collaborators: the running-game read
 * (`steampoll_read_running_app_id`), the `--steam-validateapp <id> --wait` helper run (a scripted
 * spawn whose `timeoutMs` is `VALIDATE_WAIT_TIMEOUT_MS`) under the game's abort signal, and the
 * `steam://validate/<id>` fallback (`opens`) when the helper cannot reach Steam. `input = { appId,
 * platform }`; the result is the `ExecResult`, or the thrown error as `{ threw, message }`, plus
 * whether the abort registry still holds the game's controller afterwards.
 *
 * `process.platform` is pinned per case (darwin, or linux for the unsupported-platform fallback), so
 * every CI host records the same answer. Every case is tagged `none`.
 *
 * RETIRED (90.1-26): `validateNative.ts` is deleted (D-08; validate rides the steaminstall shim since 90.1-25), and
 * the update world this runner drove it over is deleted with `depot/`, so every case is retired through
 * `retiredCases`. The committed goldens and the MANIFEST stay: `gamelib-steaminstall/tests/golden_validate.rs` replays
 * them against the Rust op, and this test keeps the manifest, the floor and the folder in step with the case list. The
 * case table and the runner that produced the goldens are not kept: to re-record, restore this file (and
 * `steamInstallUpdateWorld.ts`, `steamInstallCm.ts`) from the commit before 90.1-26.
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
const VALIDATE_FLOOR = 14

/** Every case id the validate family recorded. Each one is retired. */
const VALIDATE_CASE_IDS: readonly string[] = [
  'validate--aborted-while-waiting',
  'validate--finished-files-corrupt',
  'validate--finished-files-missing',
  'validate--helper-missing-steam-validate-fallback',
  'validate--helper-no-result-line-fallback',
  'validate--invalid-app-id',
  'validate--ok-finished',
  'validate--ok-finished-no-install-state',
  'validate--ok-untracked-handed-off',
  'validate--other-game-running-proceeds',
  'validate--refused',
  'validate--refused-running',
  'validate--unavailable-steam-validate-fallback',
  'validate--unsupported-platform-fallback'
]

describe(`steam install oracle: validate`, () => {
  const retired = retiredCases('validate', VALIDATE_CASE_IDS, MODE)

  it('retires every case: its golden stays committed for the Rust replay', () => {
    expect(retired.size).toBe(VALIDATE_CASE_IDS.length)
    expect(retired.size).toBeGreaterThanOrEqual(VALIDATE_FLOOR)
  })

  it('keeps the manifest, the floor and the folder in step with the case list', () => {
    syncManifest('validate', VALIDATE_CASE_IDS, VALIDATE_FLOOR, MODE)
    assertManifest('validate', VALIDATE_CASE_IDS, VALIDATE_FLOOR, MODE)
  })

  it('fails the floor guard on an empty case list', () => {
    expectEmptyCasesToFail('validate', VALIDATE_FLOOR)
  })
})
