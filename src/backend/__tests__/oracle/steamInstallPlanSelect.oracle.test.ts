/**
 * The Steam install plan-selection oracle (Phase 90.1, D-14): the golden/plan_select family.
 *
 * Drives the real TypeScript depot selection (`depot/select.ts`), the branch depot list
 * (`depot/plan.ts` `collectBranchDepotList`), the beta branch (`depot/betaBranch.ts`), update
 * retirement (`depotRust/retire.ts`) and the raw appinfo depot order (`depot/appinfoOrder.ts`), and
 * records each call's input and result as a golden the Rust selector (90.1-09) replays. Selection is
 * pure but order-sensitive: a JavaScript object enumerates integer-like keys in ascending numeric
 * order, while a `serde_json::Value` map sorts them as strings (90.1-RESEARCH Headline 8, Pitfall 2),
 * so the order cases use depot ids `7`, `45` and `123` and record the order the TS returns.
 *
 * Every case runs in a fresh fake HOME (D-20) and no case calls Rust: each step's `rust` is `[]`
 * (the ACF and localconfig reads go through `steamfiles_*`, which the harness answers from the
 * seeded files). Sets and Maps are recorded as arrays in the order the TS iterates them.
 *
 * RETIRED (90.1-26): `depot/select.ts`, `depot/betaBranch.ts`, `depot/appinfoOrder.ts` and `depotRust/retire.ts` are
 * deleted with `depot/` and `depotRust/` (D-08), and `acfInstalledDepots.ts` follows by name, so there is no TS left
 * to drive and every case is retired through `retiredCases`. The committed goldens and the MANIFEST stay: `gamelib-
 * steaminstall/tests/golden_plan_select.rs` replays them against the Rust selection, and this test keeps the manifest,
 * the floor and the folder in step with the case list. The case table and the runner that produced the goldens are not
 * kept: to re-record, restore this file from the commit before 90.1-26.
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
const PLAN_SELECT_FLOOR = 44

/** Every case id the plan_select family recorded. Each one is retired. */
const PLAN_SELECT_CASE_IDS: readonly string[] = [
  'plan_select--appinfo-order-raw',
  'plan_select--base-and-dlc-apps',
  'plan_select--base-depots-numeric-order',
  'plan_select--beta-branch-manifests',
  'plan_select--beta-key-absent-is-public',
  'plan_select--beta-key-from-acf',
  'plan_select--beta-key-from-localconfig',
  'plan_select--beta-key-invalid-is-public',
  'plan_select--bottle-windows-on-mac',
  'plan_select--branch-manifest-gid-present',
  'plan_select--branch-manifest-gid-public-fallback',
  'plan_select--choose-install-branch-falls-back-to-public',
  'plan_select--choose-install-branch-present',
  'plan_select--collect-branch-depot-list-complete',
  'plan_select--collect-branch-depot-list-incomplete',
  'plan_select--dlc-app-ids',
  'plan_select--dlc-app-ids-non-numeric-token',
  'plan_select--empty-app',
  'plan_select--language-english-default',
  'plan_select--language-german',
  'plan_select--list-opt-in-dlc',
  'plan_select--list-opt-in-dlc-beta-branch',
  'plan_select--opt-in-dlc-installed-derived',
  'plan_select--opt-in-dlc-off',
  'plan_select--opt-in-dlc-on',
  'plan_select--osarch-32',
  'plan_select--osarch-64-default',
  'plan_select--oslist-linux',
  'plan_select--oslist-macos',
  'plan_select--oslist-windows',
  'plan_select--ownership-channels',
  'plan_select--realm',
  'plan_select--retire-disabled-opt-in',
  'plan_select--retire-gone-depots',
  'plan_select--retire-kept-dlc-not-fetched',
  'plan_select--retire-kept-list-incomplete',
  'plan_select--retire-kept-selected',
  'plan_select--retire-kept-skipped',
  'plan_select--retire-kept-still-on-branch',
  'plan_select--select-depots-disabled-opt-in',
  'plan_select--select-depots-non-numeric-keys',
  'plan_select--select-depots-numeric-order',
  'plan_select--sharedinstall-zero-string-skips',
  'plan_select--steamdeck'
]

describe(`steam install oracle: plan_select`, () => {
  const retired = retiredCases('plan_select', PLAN_SELECT_CASE_IDS, MODE)

  it('retires every case: its golden stays committed for the Rust replay', () => {
    expect(retired.size).toBe(PLAN_SELECT_CASE_IDS.length)
    expect(retired.size).toBeGreaterThanOrEqual(PLAN_SELECT_FLOOR)
  })

  it('keeps the manifest, the floor and the folder in step with the case list', () => {
    syncManifest('plan_select', PLAN_SELECT_CASE_IDS, PLAN_SELECT_FLOOR, MODE)
    assertManifest('plan_select', PLAN_SELECT_CASE_IDS, PLAN_SELECT_FLOOR, MODE)
  })

  it('fails the floor guard on an empty case list', () => {
    expectEmptyCasesToFail('plan_select', PLAN_SELECT_FLOOR)
  })
})
