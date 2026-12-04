/**
 * The Steam auth-trigger oracle (90-01, D-14, T-90-03): the origin allowlist, the trigger label and the one-shot
 * refresh logon grant.
 *
 * RETIRED (90-18): the TypeScript trigger (`storeManagers/steam/authTrigger.ts`) is deleted. The label, the allowlist and
 * the grant are Rust state (`gamelib-steamsvc` `trigger.rs`, D-10), and the TS that is left is a shim that sends
 * `steamsvc_note_auth_trigger` and `steamsvc_note_refresh_trigger` (`session/authTriggerShim.ts`), so there is no
 * TypeScript left to drive. Every case is retired through `retiredCases`. The 40 committed goldens and the MANIFEST
 * stay: `gamelib-steamsvc/tests` (`golden/trigger`) replays them against the Rust trigger, which is where the origin
 * allowlist, the runner gate (T-d61-03) and `boot-probe` being unreachable from a renderer origin are pinned, and this
 * test keeps the manifest, the floor and the folder in step with the case list. Quick 261205-2aj deleted the
 * keyring-unlock latch, which had no reader: it removed the `unlocked` member from the goldens in place and renamed
 * the twelve cases named for it, so a re-record from before 90-18 would bring the latch back. The case table and the
 * runner that produced the goldens are not kept: to re-record, restore this file from the commit before 90-18.
 */
import {
  assertManifest,
  expectEmptyCasesToFail,
  retiredCases,
  steamSvcGoldenMode,
  syncManifest
} from 'backend/testUtils/steamServicesOracle/harness'

const FAMILY = 'trigger'
const MODE = steamSvcGoldenMode()

/**
 * The floor the test itself carries (82 D-05): lowering `MANIFEST.json` alone cannot weaken it. The recorded count is
 * the floor.
 */
export const TRIGGER_FLOOR = 40

/** Every case id the family recorded. Each one is retired. */
const CASE_IDS: readonly string[] = [
  'trigger--a-later-deliberate-note-takes-the-label',
  'trigger--boot-probe-note-does-not-grant-logon',
  'trigger--consume-twice-grant-then-null',
  'trigger--consume-with-nothing-armed-is-null',
  'trigger--grant-last-note-wins',
  'trigger--grant-survives-a-later-startup-note',
  'trigger--note-boot-probe-sets-label',
  'trigger--note-game-page-sets-label',
  'trigger--note-login-sets-label',
  'trigger--note-user-install-sets-label',
  'trigger--note-user-play-sets-label',
  'trigger--note-user-refresh-sets-label',
  'trigger--origin-__proto__-is-startup',
  'trigger--origin-action-icons-refresh-button',
  'trigger--origin-clear-cache',
  'trigger--origin-constructor-is-startup',
  'trigger--origin-empty-is-startup',
  'trigger--origin-login-success',
  'trigger--origin-mount-is-startup',
  'trigger--origin-non-string-is-startup',
  'trigger--origin-proto-chain-names-are-startup',
  'trigger--origin-push-is-startup',
  'trigger--origin-redeem-steam-key',
  'trigger--origin-steam-login',
  'trigger--origin-steam-store-exit',
  'trigger--origin-steam-sync-notice-retry',
  'trigger--origins-unmapped-stay-startup',
  'trigger--reset-clears-grant-and-label',
  'trigger--reset-drops-a-noted-label',
  'trigger--runner-all-arms',
  'trigger--runner-gog-never-arms',
  'trigger--runner-legendary-never-arms',
  'trigger--runner-match-is-case-sensitive',
  'trigger--runner-null-arms',
  'trigger--runner-other-named-never-arm',
  'trigger--runner-steam-arms',
  'trigger--runner-undefined-arms',
  'trigger--startup-note-after-boot-probe-takes-the-label',
  'trigger--startup-note-labels-startup',
  'trigger--store-exit-arms-store-exit-never-user-refresh'
]

describe('steam services oracle: trigger', () => {
  const retired = retiredCases(FAMILY, CASE_IDS, MODE)

  it('retires every case: its golden stays committed for the Rust replay', () => {
    expect(retired.size).toBe(CASE_IDS.length)
    expect(retired.size).toBeGreaterThanOrEqual(TRIGGER_FLOOR)
  })

  it('keeps the manifest, the floor and the folder in step with the case list', () => {
    syncManifest(FAMILY, CASE_IDS, TRIGGER_FLOOR, MODE)
    assertManifest(FAMILY, CASE_IDS, TRIGGER_FLOOR, MODE)
  })

  it('fails the floor guard on an empty case list', () => {
    expectEmptyCasesToFail(FAMILY, TRIGGER_FLOOR)
  })
})
