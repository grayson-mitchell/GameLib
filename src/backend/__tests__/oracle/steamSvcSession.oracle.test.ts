/**
 * The Steam session-policy oracle (90-04, D-14, D-10): `SteamUser` over `RustCmSession`, recorded
 * from the real TypeScript before the Rust session policy (90-08) ports it. What a golden pins:
 * every acquire refusal and its side effect (`credentialsMissing` for an absent token, the failure
 * and the credential-refusal verdict for a rejected logon), the sign-out generation fence while a
 * logon is in flight, the `healthy` verdict on success, `acquireOpen`, `ensureConnected`, and the
 * lease table (`getClient()` follows the latest held lease; with none held a call fails
 * `leaseUnknown`, 79 C1/CR-01).
 *
 * The user is built by `createTestSteamUser` over the real slot store (`SidecarKeyringTokenStore`)
 * and a real config store seeded through the store layer, with the harness's scripted
 * `requestRustInvoke`. The verdict path is the real `applySignInVerdict`: a call-through spy notes
 * each call (store, outcome, epoch, result) as an `applySignInVerdict` outcome, so a `healthy`
 * verdict that changed nothing is still on the record. Nothing else is mocked.
 *
 * `GAMELIB_WRITE_STEAMSVC_GOLDEN=1` writes the goldens (TS only, never from Rust); the default
 * compares. A wrong-looking recorded behaviour is recorded as it is and listed as a D-18 candidate
 * in the plan's SUMMARY; it is never fixed inside a golden diff.
 */
import * as verdictModule from 'backend/signInProbe/verdict'
import { SidecarKeyringTokenStore } from 'backend/sidecar/keyringTokenStore'
import type { SteamUser } from 'backend/storeManagers/steam/user'
import type { AuthenticatedLease } from 'backend/storeManagers/steam/userTypes'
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
  type GoldenStep,
  type SteamSvcOracleProfile
} from 'backend/testUtils/steamServicesOracle/harness'
import { createTestSteamSession } from 'backend/testUtils/testSteamSession'
import { createTestSteamUser } from 'backend/testUtils/testSteamUser'
import { createTestTokenStoreSlot } from 'backend/testUtils/testTokenStore'

const FAMILY = 'session'
const MODE = steamSvcGoldenMode()

/**
 * The floor the test itself carries (82 D-05): lowering `MANIFEST.json` alone cannot weaken it. The
 * recorded count is the floor.
 */
export const SESSION_FLOOR = 1

const TOKEN = 'fake-refresh-token-0001'
const STEAM_ID = '76561190000000001'

// ---------------------------------------------------------------------------------------------
// Scripting helpers
// ---------------------------------------------------------------------------------------------

/** A scripted channel reply that rejects with this message. */
class Rejects {
  constructor(readonly message: string) {}
}

/**
 * Scripts `channel` with an ordered queue of replies: a value, a `Rejects`, or a function (its
 * result, possibly a promise, is the reply). The returned list is what is left unused.
 */
function queue(
  p: SteamSvcOracleProfile,
  channel: string,
  replies: unknown[]
): unknown[] {
  const left = [...replies]
  p.scriptRust(channel, (): unknown => {
    if (left.length === 0) {
      throw new Error(`${channel} called more than scripted`)
    }
    const next = left.shift()
    if (next instanceof Rejects) throw new Error(next.message)
    if (typeof next === 'function') return (next as () => unknown)()
    return next
  })
  return left
}

/** Lets fire-and-forget Rust calls (a lease release) settle before the step is closed. */
const settle = (): Promise<void> => new Promise((r) => setImmediate(r))

const acquireOk = (leaseId: number, steamId = STEAM_ID) => ({
  ok: true,
  leaseId,
  steamId
})

const licensesOk = (ids: number[]) => ({
  ok: true,
  result: ids.map((package_id) => ({ package_id }))
})

const SYNTHETIC_ACCOUNT = {
  isLoggedIn: true,
  userData: { username: 'synthetic-user', steamId: STEAM_ID }
}

const shapeLease = (lease: AuthenticatedLease) =>
  lease.ok
    ? {
        ok: true,
        steamId: lease.client.steamID?.getSteamID64() ?? null,
        licenses: lease.client.licenses
      }
    : { ok: false, reason: lease.reason }

// ---------------------------------------------------------------------------------------------
// The case model
// ---------------------------------------------------------------------------------------------

interface Ctx {
  p: SteamSvcOracleProfile
  user: SteamUser
  /** Closes one step: what was recorded since the last one, the config and the time. */
  step(op: string, input: unknown, result: unknown): void
  /** Scripts a channel with a queue and tracks it for `assertDrained`. */
  script(channel: string, replies: unknown[]): void
  /** Fails the case when a scripted queue was not used up (the script and the TS disagree). */
  assertDrained(): void
}

interface SessionCase {
  id: string
  tag: GateTag
  /** Seeded into `steam_store/config.json`; `null` leaves the file absent. */
  config: Record<string, unknown> | null
  run(ctx: Ctx): Promise<void>
}

/** The `healthy` verdict site: one acquire answering ok, with the keyring read once. */
const SIGN_IN: GateTag = 'sign-in'

function sessionCases(): SessionCase[] {
  return [
    {
      id: 'session--acquire-ok-healthy',
      tag: SIGN_IN,
      config: SYNTHETIC_ACCOUNT,
      async run(c) {
        c.p.scriptRust('keyring_get', TOKEN)
        c.script('steamcm_session_acquire', [acquireOk(1)])
        c.script('steamcm_licenses', [licensesOk([10, 20])])
        c.script('steamcm_product_info', [
          {
            ok: true,
            result: {
              apps: { 10: { changenumber: 1 } },
              packages: {},
              unknownApps: [],
              unknownPackages: []
            }
          }
        ])
        c.script('steamcm_session_release', [{ ok: true }])

        const input = { reason: 'user-install' } as const
        const lease = await c.user.acquireAuthenticated(input)
        c.step('acquireAuthenticated', input, shapeLease(lease))
        if (!lease.ok) throw new Error('the tracer acquire must succeed')

        const info = await lease.client.getProductInfo([10], [])
        c.step(
          'client.getProductInfo',
          { apps: [10], packages: [] },
          { apps: Object.keys(info.apps), unknownApps: info.unknownApps }
        )

        lease.release()
        await settle()
        c.step('release', {}, { released: true })
        c.assertDrained()
      }
    }
  ]
}

// ---------------------------------------------------------------------------------------------
// The runner
// ---------------------------------------------------------------------------------------------

async function runCase(c: SessionCase): Promise<GoldenCase> {
  return withSteamSvcOracleProfile(async (p) => {
    const seedConfig = c.config === null ? null : seedSteamConfig(p, c.config)

    // A call-through spy: the real verdict runs, and its call is noted as an outcome.
    const realApply = verdictModule.applySignInVerdict
    const spy = jest
      .spyOn(verdictModule, 'applySignInVerdict')
      .mockImplementation(((deps, store, outcome, epochAtStart) => {
        const result = realApply(deps, store, outcome, epochAtStart)
        p.recordOutcome(
          'applySignInVerdict',
          store,
          outcome,
          epochAtStart,
          result
        )
        return result
      }) as typeof realApply)

    try {
      const steamSession = createTestSteamSession()
      const user = createTestSteamUser({
        stores: p.stores,
        steamSession,
        signIn: p.signIn,
        tokenStore: createTestTokenStoreSlot(
          new SidecarKeyringTokenStore(p.requestRustInvoke)
        ),
        sendFrontendMessage: ((channel: string, ...args: unknown[]) => {
          p.emits.push({
            channel,
            args: JSON.parse(JSON.stringify(args)) as unknown[]
          })
          return true
        }) as never,
        rustInvoke: { requestRustInvoke: p.requestRustInvoke }
      })

      const steps: GoldenStep[] = []
      const queues: Array<[string, unknown[]]> = []
      const ctx: Ctx = {
        p,
        user,
        step: (op, input, result) =>
          void steps.push(recordStep(p, op, input, result)),
        script: (channel, replies) =>
          void queues.push([channel, queue(p, channel, replies)]),
        assertDrained: () => {
          for (const [channel, left] of queues) {
            expect({ channel, unused: left.length }).toEqual({
              channel,
              unused: 0
            })
          }
        }
      }
      await c.run(ctx)
      return {
        family: FAMILY,
        case: c.id,
        tag: c.tag,
        platform: p.platform,
        seed: { config: seedConfig, metadata: null, files: {} },
        steps
      }
    } finally {
      spy.mockRestore()
    }
  })
}

// ---------------------------------------------------------------------------------------------
// The oracle
// ---------------------------------------------------------------------------------------------

describe('steam services oracle: session', () => {
  const cases = sessionCases()
  const retired = retiredCases(FAMILY, [], MODE)

  it.each(
    cases.filter((c) => !retired.has(c.id)).map((c) => [c.id, c] as const)
  )('%s', async (_id, c) => {
    const golden = await runCase(c)
    writeOrCompareGolden(FAMILY, c.id, golden, MODE)
  })

  it('keeps the manifest, the floor and the folder in step with the case list', () => {
    const ids = cases.map((c) => c.id)
    syncManifest(FAMILY, ids, SESSION_FLOOR, MODE)
    assertManifest(FAMILY, ids, SESSION_FLOOR, MODE)
  })

  it('fails the floor guard on an empty case list', () => {
    expectEmptyCasesToFail(FAMILY, SESSION_FLOOR)
  })
})
