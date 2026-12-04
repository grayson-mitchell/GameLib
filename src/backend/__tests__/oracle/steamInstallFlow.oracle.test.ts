/**
 * The Steam install flow oracle (Phase 90.1, D-14): the golden/install_flow family.
 *
 * golden/install_flow recorded the native install terminal and the steam://install hand-off from the
 * TypeScript, before the Rust `install.rs` port (90.1-15) replaced them: op `install` (`installDepotDownload`
 * and the run it registered, up to the `handoff` value), op `installConcurrent` (the T-23-12 join and the
 * T-23-15 teardown-then-restart) and op `handoffInstall` (the `steam://install` branch of `install()`).
 *
 * RETIRED (90.1-22): `gameInstall.ts` and `gameInstallDepot.ts` are deleted (D-08). The install terminal and the
 * hand-off are Rust's (`steaminstall_install`, `steaminstall_handoff`); the TS that is left is the route shell
 * (`installRouteShell.ts`, routing and the adoption tail, which these goldens never recorded) and `installFlight.ts`
 * (the in-flight join and the cancel), both tested over scripted channels in their own suites. There is no TS
 * terminal left to drive, so every case is retired through `retiredCases`. The 30 committed goldens and the
 * MANIFEST stay: `gamelib-steaminstall/tests/golden_install_flow.rs` replays them against the Rust op, and this test
 * keeps the manifest, the floor and the folder in step with the case list. The case table and the runner that
 * produced the goldens are not kept: to re-record, restore this file from the commit before 90.1-22.
 */
import {
  assertManifest,
  expectEmptyCasesToFail,
  retiredCases,
  steamInstallGoldenMode,
  syncManifest
} from 'backend/testUtils/steamInstallOracle/harness'

const FAMILY = 'install_flow'
const MODE = steamInstallGoldenMode()

/**
 * The floor the test itself carries (82 D-05): lowering `MANIFEST.json` alone cannot weaken it. The
 * recorded count is the floor.
 */
const INSTALL_FLOW_FLOOR = 30

/** Every case id the family recorded. Each one is retired. */
const CASE_IDS: readonly string[] = [
  'install_flow--abort-during-client-gate',
  'install_flow--abort-during-target-resolve',
  'install_flow--bottle-target',
  'install_flow--bridge-target',
  'install_flow--cancel-marks-incomplete',
  'install_flow--error-classified',
  'install_flow--gate-needs-install-deferred',
  'install_flow--gate-needs-launch-deferred',
  'install_flow--gate-non-numeric-appid',
  'install_flow--gate-unusable-reply',
  'install_flow--handoff-client-not-ready',
  'install_flow--handoff-installapp-error',
  'install_flow--handoff-installapp-ok',
  'install_flow--handoff-installapp-unavailable',
  'install_flow--handoff-non-numeric-appid',
  'install_flow--handoff-open-and-poll',
  'install_flow--installdir-fallback',
  'install_flow--installed-at-start-unparseable',
  'install_flow--installed-at-start',
  'install_flow--join-live-run',
  'install_flow--lease-refused-client-not-ready',
  'install_flow--lease-refused-logon-rejected',
  'install_flow--lease-refused-not-signed-in',
  'install_flow--lease-refused-shutting-down',
  'install_flow--lease-refused-token-absent',
  'install_flow--lease-refused-token-unreadable',
  'install_flow--native-ok-handoff',
  'install_flow--opt-in-dlc-chosen',
  'install_flow--teardown-then-restart',
  'install_flow--unsafe-pics-installdir'
]

describe(`steam install oracle: ${FAMILY}`, () => {
  const retired = retiredCases(FAMILY, CASE_IDS, MODE)

  it('retires every case: its golden stays committed for the Rust replay', () => {
    expect(retired.size).toBe(CASE_IDS.length)
    expect(retired.size).toBeGreaterThanOrEqual(INSTALL_FLOW_FLOOR)
  })

  it('keeps the manifest, the floor and the folder in step with the case list', () => {
    syncManifest(FAMILY, CASE_IDS, INSTALL_FLOW_FLOOR, MODE)
    assertManifest(FAMILY, CASE_IDS, INSTALL_FLOW_FLOOR, MODE)
  })

  it('fails the floor guard on an empty case list', () => {
    expectEmptyCasesToFail(FAMILY, INSTALL_FLOW_FLOOR)
  })
})
