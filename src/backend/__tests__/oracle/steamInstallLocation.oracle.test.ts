/**
 * The Steam install-location oracle (Phase 90.1, D-14): the golden/install_location family.
 *
 * Drives the real TypeScript install target (`installLocation.ts`: `resolveSteamInstallTarget`,
 * `resolveSteamLibraryRoot`, `listSteamLibraryTargets`, `sanitizeInstalldir`,
 * `fallbackInstalldirFor`), the ACF reads (`acfInstalldir.ts`, `acfInstalledDepots.ts`) and the
 * bridge-bottle facts the Rust `bridge_facts` module ports (`bridgeBottle.ts`:
 * `bridgeBottleNameFor`, `isBridgeBottleReady`, `findBridgeInstallBottle`) over a fake HOME seeded
 * per platform with `libraryfolders.vdf`, `appmanifest_<id>.acf` and Steam roots, and records each
 * call as a golden the Rust location module replays. The install target is the path-safety boundary
 * (T-37-01, T-90.1-03): every unsafe installdir is pinned as a rejection, so the port cannot widen it.
 *
 * Every case runs in a fresh fake HOME (D-20). The Steam files are read through `steamfiles_*`, which
 * the harness answers from the seed; the one Rust call a case may record is the anonymous PICS read
 * (`steamcm_anon_product_info`), scripted per case. `seed.config` holds the global settings slice the
 * code reads (`defaultSteamPath`). A thrown error is recorded as `{ threw, message }`.
 *
 * RETIRED (90.1-26): `installLocation.ts`, `acfInstalldir.ts` and `acfInstalledDepots.ts` are deleted (D-08; the
 * install target is Rust's, and the installdir sanitiser's sync TS twin is `installdirShape.ts`), so there is no TS
 * left to drive and every case is retired through `retiredCases`. The committed goldens and the MANIFEST stay:
 * `gamelib-steaminstall/tests/golden_install_location.rs` replays them against the Rust op, and this test keeps the
 * manifest, the floor and the folder in step with the case list. The case table and the runner that produced the
 * goldens are not kept: to re-record, restore this file from the commit before 90.1-26.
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
const INSTALL_LOCATION_FLOOR = 43

/** Every case id the install_location family recorded. Each one is retired. */
const INSTALL_LOCATION_CASE_IDS: readonly string[] = [
  'install_location--acf-installdir-absent',
  'install_location--acf-installdir-blank',
  'install_location--acf-installdir-malformed',
  'install_location--acf-installdir-present',
  'install_location--acf-installed-depots-absent',
  'install_location--acf-installed-depots-malformed',
  'install_location--acf-installed-depots-present',
  'install_location--bridge-bottle-name-for',
  'install_location--bridge-bottle-ready',
  'install_location--bridge-find-no-bottle',
  'install_location--bridge-find-per-game-with-manifest',
  'install_location--bridge-find-per-game-without-manifest',
  'install_location--bridge-find-per-game-without-manifest-no-legacy',
  'install_location--bridge-find-program-files-layout',
  'install_location--bridge-find-shared-bottle-manifest-is-never-found',
  'install_location--fallback-installdir-for',
  'install_location--library-root',
  'install_location--library-targets-missing-folder',
  'install_location--library-targets-one',
  'install_location--library-targets-quoted-steam-path',
  'install_location--library-targets-several',
  'install_location--sanitize-empty-falls-back',
  'install_location--sanitize-safe-names',
  'install_location--sanitize-unsafe-absolute',
  'install_location--sanitize-unsafe-dot-control-quote',
  'install_location--sanitize-unsafe-drive-qualified',
  'install_location--sanitize-unsafe-reserved-windows-name',
  'install_location--sanitize-unsafe-separator',
  'install_location--sanitize-unsafe-traversal',
  'install_location--target-fallback-pics-blank',
  'install_location--target-fallback-pics-rejects',
  'install_location--target-fallback-public-only',
  'install_location--target-installdir-from-acf',
  'install_location--target-installdir-from-acf-blank-uses-pics',
  'install_location--target-missing-libraryfolders',
  'install_location--target-no-registered-library',
  'install_location--target-non-numeric-appid',
  'install_location--target-override-each-library',
  'install_location--target-override-second-library',
  'install_location--target-override-unregistered-falls-back',
  'install_location--target-primary-from-pics',
  'install_location--target-unsafe-from-acf',
  'install_location--target-unsafe-from-pics'
]

describe(`steam install oracle: install_location`, () => {
  const retired = retiredCases(
    'install_location',
    INSTALL_LOCATION_CASE_IDS,
    MODE
  )

  it('retires every case: its golden stays committed for the Rust replay', () => {
    expect(retired.size).toBe(INSTALL_LOCATION_CASE_IDS.length)
    expect(retired.size).toBeGreaterThanOrEqual(INSTALL_LOCATION_FLOOR)
  })

  it('keeps the manifest, the floor and the folder in step with the case list', () => {
    syncManifest(
      'install_location',
      INSTALL_LOCATION_CASE_IDS,
      INSTALL_LOCATION_FLOOR,
      MODE
    )
    assertManifest(
      'install_location',
      INSTALL_LOCATION_CASE_IDS,
      INSTALL_LOCATION_FLOOR,
      MODE
    )
  })

  it('fails the floor guard on an empty case list', () => {
    expectEmptyCasesToFail('install_location', INSTALL_LOCATION_FLOOR)
  })
})
