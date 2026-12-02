/**
 * The Steam boot-probe oracle (90-01, D-14): `SteamUser.probeCredentialPresence()` recorded from the
 * real TypeScript before the Rust probe (90-07) ports it. The probe is a keyring read and nothing
 * else: a signed-out account answers `unknown` before the `boot-probe` trigger is noted (so it never
 * unlocks the keyring gate and never reads the keyring), a signed-in account notes the trigger and
 * reads the Steam slot once, and the outcome maps present -> `healthy`, absent -> `expired`,
 * unreadable (timeout or unavailable) -> `unknown`, a thrown read -> `unknown`. No CM connection is
 * opened (D-21), which a case records as an empty `rust` list.
 *
 * The user is built by `createTestSteamUser` over the real slot store (`SidecarKeyringTokenStore`)
 * and a real config store seeded through the store layer, with the harness's scripted
 * `requestRustInvoke`. The one exception is `signed-in-thrown-read`: the real slot store is total (it
 * never rejects), so a read that throws needs a store double whose `readToken` rejects.
 *
 * `GAMELIB_WRITE_STEAMSVC_GOLDEN=1` writes the goldens (TS only, never from Rust); the default
 * compares. A wrong-looking recorded behaviour is recorded as it is and listed as a D-18 candidate in
 * the plan's SUMMARY; it is never fixed inside a golden diff.
 */
import { SidecarKeyringTokenStore } from 'backend/sidecar/keyringTokenStore'
import type { TokenStore } from 'backend/storeManagers/steam/tokenStore'
import {
  assertManifest,
  expectEmptyCasesToFail,
  recordStep,
  retiredCases,
  seedSteamConfig,
  steamSvcGoldenMode,
  syncManifest,
  withSteamSvcOracleProfile,
  writeOrCompareGolden,
  type GateTag,
  type GoldenCase,
  type GoldenStep
} from 'backend/testUtils/steamServicesOracle/harness'
import { createTestSteamSession } from 'backend/testUtils/testSteamSession'
import { createTestSteamUser } from 'backend/testUtils/testSteamUser'
import { createTestTokenStoreSlot } from 'backend/testUtils/testTokenStore'

const FAMILY = 'probe'
const MODE = steamSvcGoldenMode()

/**
 * The floor the test itself carries (82 D-05): lowering `MANIFEST.json` alone cannot weaken it. The
 * recorded count is the floor.
 */
export const PROBE_FLOOR = 9

const TOKEN = 'fake-refresh-token-0001'

// ---------------------------------------------------------------------------------------------
// The case model
// ---------------------------------------------------------------------------------------------

type KeyringGet = { reply: string | null } | { reject: string }

interface ProbeCase {
  id: string
  tag: GateTag
  /** `isLoggedIn` in `steam_store/config.json`: absent (no file), false or true. */
  loggedIn: 'absent' | false | true
  /** The queue of `keyring_get` behaviours, one per call in order. */
  get?: KeyringGet[]
  /** How many probes the case runs, back to back (default 1). */
  probes?: number
  /** A token store whose `readToken` rejects, in place of the real slot store. */
  thrownRead?: boolean
}

const TIMEOUT = 'keyring:timeout'
const UNAVAILABLE = 'keyring:unavailable:Platform secure storage failure'

const SIGNED_OUT: GateTag = 'sign-in'
const SIGNED_IN: GateTag = 'crash-boot-reconcile'

function probeCases(): ProbeCase[] {
  return [
    // Signed out: unknown, no keyring call, no trigger note.
    {
      id: 'probe--signed-out-flag-absent',
      tag: SIGNED_OUT,
      loggedIn: 'absent'
    },
    { id: 'probe--signed-out-flag-false', tag: SIGNED_OUT, loggedIn: false },
    // Signed in: one keyring read under `boot-probe`, and the outcome map.
    {
      id: 'probe--signed-in-present-is-healthy',
      tag: SIGNED_IN,
      loggedIn: true,
      get: [{ reply: TOKEN }]
    },
    {
      id: 'probe--signed-in-absent-is-expired',
      tag: SIGNED_IN,
      loggedIn: true,
      get: [{ reply: null }]
    },
    {
      id: 'probe--signed-in-unreadable-timeout-is-unknown',
      tag: SIGNED_IN,
      loggedIn: true,
      get: [{ reject: TIMEOUT }]
    },
    {
      id: 'probe--signed-in-unreadable-unavailable-is-unknown',
      tag: SIGNED_IN,
      loggedIn: true,
      get: [{ reject: UNAVAILABLE }]
    },
    {
      id: 'probe--signed-in-thrown-read-is-unknown',
      tag: SIGNED_IN,
      loggedIn: true,
      thrownRead: true
    },
    // A second probe is served from the slot store's cache or failure memo: no second get.
    {
      id: 'probe--signed-in-second-probe-served-from-cache',
      tag: SIGNED_IN,
      loggedIn: true,
      get: [{ reply: TOKEN }],
      probes: 2
    },
    {
      id: 'probe--signed-in-second-probe-inside-failure-memo',
      tag: SIGNED_IN,
      loggedIn: true,
      get: [{ reject: TIMEOUT }],
      probes: 2
    }
  ]
}

// ---------------------------------------------------------------------------------------------
// The runner
// ---------------------------------------------------------------------------------------------

async function runCase(c: ProbeCase): Promise<GoldenCase> {
  return withSteamSvcOracleProfile(async (p) => {
    const queue = [...(c.get ?? [])]
    p.scriptRust('keyring_get', (): unknown => {
      const next = queue.shift()
      if (!next)
        throw new Error(`${c.id}: keyring_get called more than scripted`)
      if ('reject' in next) throw new Error(next.reject)
      return next.reply
    })

    const seedConfig =
      c.loggedIn === 'absent'
        ? null
        : seedSteamConfig(p, { isLoggedIn: c.loggedIn })

    const steamSession = createTestSteamSession()
    const thrower: TokenStore = {
      isAvailable: () => Promise.resolve(true),
      getToken: () => Promise.resolve(''),
      setToken: () => Promise.resolve(),
      clearToken: () => Promise.resolve(),
      readToken: () => Promise.reject(new Error('keyring exploded'))
    }
    const user = createTestSteamUser({
      stores: p.stores,
      steamSession,
      signIn: p.signIn,
      tokenStore: createTestTokenStoreSlot(
        c.thrownRead
          ? thrower
          : new SidecarKeyringTokenStore(p.requestRustInvoke)
      ),
      rustInvoke: { requestRustInvoke: p.requestRustInvoke }
    })

    const steps: GoldenStep[] = []
    for (let i = 0; i < (c.probes ?? 1); i++) {
      const outcome = await user.probeCredentialPresence()
      steps.push(
        recordStep(
          p,
          'probeCredentialPresence',
          { op: 'probeCredentialPresence' },
          {
            outcome,
            label: steamSession.authTrigger.currentTriggerLabel(),
            unlocked: steamSession.authTrigger.isSteamAuthUnlocked()
          }
        )
      )
    }
    expect(queue).toEqual([])
    return {
      family: FAMILY,
      case: c.id,
      tag: c.tag,
      platform: p.platform,
      seed: { config: seedConfig, metadata: null, files: {} },
      steps
    }
  })
}

// ---------------------------------------------------------------------------------------------
// The oracle
// ---------------------------------------------------------------------------------------------

describe('steam services oracle: probe', () => {
  const cases = probeCases()
  const retired = retiredCases(FAMILY, [], MODE)

  it.each(
    cases.filter((c) => !retired.has(c.id)).map((c) => [c.id, c] as const)
  )('%s', async (_id, c) => {
    const golden = await runCase(c)
    writeOrCompareGolden(FAMILY, c.id, golden, MODE)
  })

  it('keeps the manifest, the floor and the folder in step with the case list', () => {
    const ids = cases.map((c) => c.id)
    syncManifest(FAMILY, ids, PROBE_FLOOR, MODE)
    assertManifest(FAMILY, ids, PROBE_FLOOR, MODE)
  })

  it('fails the floor guard on an empty case list', () => {
    expectEmptyCasesToFail(FAMILY, PROBE_FLOOR)
  })
})
